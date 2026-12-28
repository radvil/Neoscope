use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

/// How long a currency search waits for the initial rates fetch to land
/// before answering empty. Bounded under the daemon's 3s plugin timeout;
/// the background fetch continues afterwards, so the next search succeeds.
const RATES_WAIT_BUDGET: Duration = Duration::from_millis(2000);

#[derive(Clone, Default)]
struct RatesState {
    rates: BTreeMap<String, f64>,
    fetched_at: Option<Instant>,
    started: bool,
    /// A fetch attempt is currently running (background thread).
    fetching: bool,
    /// At least one fetch attempt has completed (success or failure).
    attempted: bool,
    rates_url: String,
}

#[derive(Clone)]
struct State {
    options: Value,
    config: Value,
    rates: Arc<Mutex<RatesState>>,
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut state = State {
        options: json!({}),
        config: json!({}),
        rates: Arc::new(Mutex::new(RatesState::default())),
    };
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match decode_line(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    json!({"id":0,"error":{"code":"bad_request","message":e.to_string()}})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        let resp = handle(&req, &mut state);
        let out = match encode_line(&resp) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if stdout.write_all(out.as_bytes()).is_err() {
            break;
        }
        if stdout.flush().is_err() {
            break;
        }
        if req.method == "shutdown" {
            break;
        }
    }
}

fn handle(req: &Request, state: &mut State) -> Response {
    match req.method.as_str() {
        "init" => {
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            if let Some(cfg) = req.params.get("config") {
                state.config = cfg.clone();
            }
            ensure_rates(state);
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            if let Some(cfg) = req.params.get("config") {
                state.config = cfg.clone();
            }
            ensure_rates(state);
            let items = search(query, state);
            Response::ok(req.id, json!({"items": items}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let value = payload
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if value.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing value"}));
            }
            let full = payload
                .get("full")
                .and_then(Value::as_str)
                .unwrap_or(&value)
                .trim()
                .to_string();
            let text = if secondary { full } else { value };
            let ok = copy_to_clipboard(&text);
            Response::ok(req.id, json!({"ok": ok, "copied": text}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn search(query: &str, state: &State) -> Vec<Value> {
    let q = query.trim();
    if q.is_empty() || q.starts_with('/') {
        return vec![];
    }
    if let Some(item) = currency_result(q, state) {
        return vec![item];
    }
    if let Some(item) = unit_result(q) {
        return vec![item];
    }
    vec![]
}
fn ensure_rates(state: &State) {
    if !currency_enabled(state) {
        return;
    }
    let mut st = match state.rates.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    if st.started {
        return;
    }
    st.started = true;
    let url = state
        .options
        .get("ratesUrl")
        .and_then(Value::as_str)
        .unwrap_or("https://open.er-api.com/v6/latest/USD")
        .to_string();
    let refresh = state
        .options
        .get("refreshSeconds")
        .and_then(Value::as_f64)
        .unwrap_or(3600.0)
        .max(60.0);
    st.rates_url = url.clone();
    drop(st);
    let rates = state.rates.clone();
    std::thread::spawn(move || rates_loop(rates, url, refresh));
}

fn currency_enabled(state: &State) -> bool {
    if let Some(v) = state.config.get("currency") {
        return v.as_bool().unwrap_or(true);
    }
    if let Some(v) = state.options.get("currency") {
        return v.as_bool().unwrap_or(true);
    }
    true
}

fn rates_loop(rates: Arc<Mutex<RatesState>>, url: String, refresh_secs: f64) {
    loop {
        if let Ok(mut st) = rates.lock() {
            st.fetching = true;
        }
        let result = fetch_rates(&url);
        let succeeded = result.is_ok();
        if let Ok(mut st) = rates.lock() {
            st.fetching = false;
            st.attempted = true;
            if let Ok(map) = result {
                st.rates = map;
                st.fetched_at = Some(Instant::now());
            }
        }
        if succeeded {
            std::thread::sleep(Duration::from_secs(refresh_secs as u64));
        } else {
            std::thread::sleep(Duration::from_secs(300));
        }
    }
}

/// Wait (bounded by `RATES_WAIT_BUDGET`) for the initial rates fetch to
/// land. Returns early when rates are present, when an attempt has
/// finished without rates (failure — don't burn the budget), or when the
/// budget expires with a fetch still in flight (the background thread
/// keeps going; a later search will see the rates).
fn wait_for_rates(state: &State) {
    let started = Instant::now();
    loop {
        match state.rates.lock() {
            Ok(st) => {
                if !st.rates.is_empty() {
                    return;
                }
                // Last attempt finished and none is running: don't wait.
                // (Before the first attempt lands, `attempted` is false
                // and we keep waiting for the in-flight fetch.)
                if st.attempted && !st.fetching {
                    return;
                }
            }
            Err(_) => return,
        }
        if started.elapsed() >= RATES_WAIT_BUDGET {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn fetch_rates(url: &str) -> Result<BTreeMap<String, f64>, String> {
    // No new deps: use curl/wget if available.
    let out = Command::new("curl")
        .args(["-fsS", "--max-time", "5", url])
        .stdin(Stdio::null())
        .output()
        .or_else(|_| {
            Command::new("wget")
                .args(["-qO-", "-T", "5", url])
                .stdin(Stdio::null())
                .output()
        })
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("fetch failed".to_string());
    }
    let data: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let rates = data
        .get("rates")
        .and_then(Value::as_object)
        .ok_or("missing rates")?;
    let mut map = BTreeMap::new();
    for (k, v) in rates {
        if let Some(n) = v.as_f64() {
            if n.is_finite() {
                map.insert(k.to_uppercase(), n);
            }
        }
    }
    if map.is_empty() {
        return Err("empty rates".to_string());
    }
    Ok(map)
}

fn parse_amount(token: &str) -> Option<f64> {
    let mut t = token.trim().to_lowercase();
    let mut mult = 1.0f64;
    for (suffix, m) in [
        ("ribu", 1e3),
        ("rb", 1e3),
        ("juta", 1e6),
        ("jt", 1e6),
        ("k", 1e3),
    ] {
        if t.ends_with(suffix) && t.len() > suffix.len() {
            mult = m;
            t.truncate(t.len() - suffix.len());
            break;
        }
    }
    if t.is_empty() || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let v = if t.contains(',') && t.contains('.') {
        if t.rfind(',') > t.rfind('.') {
            t.replace('.', "").replace(',', ".").parse::<f64>().ok()?
        } else {
            t.replace(',', "").parse::<f64>().ok()?
        }
    } else if is_grouped(&t, ',') || is_grouped(&t, '.') {
        t.replace([',', '.'], "").parse::<f64>().ok()?
    } else if t.contains(',') {
        if t.matches(',').count() == 1 {
            t.replace(',', ".").parse::<f64>().ok()?
        } else {
            t.replace(',', "").parse::<f64>().ok()?
        }
    } else {
        t.parse::<f64>().ok()?
    };
    Some(v * mult)
}
fn is_grouped(s: &str, sep: char) -> bool {
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() < 2 {
        return false;
    }
    if parts[0].is_empty() || parts[0].len() > 3 || !parts[0].chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    parts[1..]
        .iter()
        .all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
}
fn format_number(v: f64) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    if v == 0.0 {
        return Some("0".to_string());
    }
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e16 {
        return Some(format!("{}", v.round() as i64));
    }
    let mut s = format!("{:.10}", v);
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() {
        Some("0".to_string())
    } else {
        Some(s)
    }
}
fn format_money(v: f64) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    if v == 0.0 {
        return Some("0".to_string());
    }
    if v.abs() >= 1.0 {
        return format_number(v);
    }
    let mut s = format!("{:.10}", v);
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() {
        Some("0".to_string())
    } else {
        Some(s)
    }
}
#[derive(Clone, Copy)]
struct UnitDef {
    category: &'static str,
    factor: f64,
    display: &'static str,
    canonical: &'static str,
}

fn unit_def(token: &str) -> Option<UnitDef> {
    let raw = token.trim();
    // exact-case for bits
    match raw {
        "Kb" => {
            return Some(UnitDef {
                category: "data",
                factor: 125.0,
                display: "Kb",
                canonical: "Kb",
            })
        }
        "Mb" => {
            return Some(UnitDef {
                category: "data",
                factor: 125_000.0,
                display: "Mb",
                canonical: "Mb",
            })
        }
        "Gb" => {
            return Some(UnitDef {
                category: "data",
                factor: 125_000_000.0,
                display: "Gb",
                canonical: "Gb",
            })
        }
        "Tb" => {
            return Some(UnitDef {
                category: "data",
                factor: 125_000_000_000.0,
                display: "Tb",
                canonical: "Tb",
            })
        }
        _ => {}
    }
    let t = raw.to_lowercase();
    let (cat, factor, disp, canon) = match t.as_str() {
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => {
            ("length", 1e-3, "mm", "mm")
        }
        "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => {
            ("length", 1e-2, "cm", "cm")
        }
        "m" | "meter" | "meters" | "metre" | "metres" => ("length", 1.0, "m", "m"),
        "km" | "kilometer" | "kilometers" | "kilometre" | "kilometres" => {
            ("length", 1e3, "km", "km")
        }
        "in" | "inch" | "inches" => ("length", 0.0254, "in", "in"),
        "ft" | "foot" | "feet" => ("length", 0.3048, "ft", "ft"),
        "yd" | "yard" | "yards" => ("length", 0.9144, "yd", "yd"),
        "mi" | "mile" | "miles" => ("length", 1609.344, "mi", "mi"),

        "mg" | "milligram" | "milligrams" => ("mass", 1e-6, "mg", "mg"),
        "g" | "gram" | "grams" => ("mass", 1e-3, "g", "g"),
        "kg" | "kilogram" | "kilograms" => ("mass", 1.0, "kg", "kg"),
        "oz" | "ounce" | "ounces" => ("mass", 0.028349523125, "oz", "oz"),
        "lb" | "lbs" | "pound" | "pounds" => ("mass", 0.45359237, "lb", "lb"),

        "ml" | "milliliter" | "milliliters" | "millilitre" | "millilitres" => {
            ("volume", 1e-3, "ml", "ml")
        }
        "l" | "liter" | "liters" | "litre" | "litres" => ("volume", 1.0, "l", "l"),
        "floz" => ("volume", 0.0295735295625, "floz", "floz"),
        "gal" | "gallon" | "gallons" => ("volume", 3.785411784, "gal", "gal"),

        "b" | "byte" | "bytes" => ("data", 1.0, "b", "b"),
        "kb" | "kilobyte" | "kilobytes" => ("data", 1e3, "kb", "kb"),
        "mb" | "megabyte" | "megabytes" => ("data", 1e6, "mb", "mb"),
        "gb" | "gigabyte" | "gigabytes" => ("data", 1e9, "gb", "gb"),
        "tb" | "terabyte" | "terabytes" => ("data", 1e12, "tb", "tb"),

        "ms" | "millisecond" | "milliseconds" => ("time", 1e-3, "ms", "ms"),
        "s" | "sec" | "secs" | "second" | "seconds" => ("time", 1.0, "s", "s"),
        "min" | "mins" | "minute" | "minutes" => ("time", 60.0, "min", "min"),
        "h" | "hr" | "hrs" | "hour" | "hours" => ("time", 3600.0, "h", "h"),
        "d" | "day" | "days" => ("time", 86400.0, "d", "d"),
        "wk" | "week" | "weeks" => ("time", 604800.0, "wk", "wk"),

        "c" | "°c" | "celsius" => ("temp", 0.0, "°C", "c"),
        "f" | "°f" | "fahrenheit" => ("temp", 0.0, "°F", "f"),
        "k" | "kelvin" => ("temp", 0.0, "K", "k"),
        _ => return None,
    };
    Some(UnitDef {
        category: cat,
        factor,
        display: disp,
        canonical: canon,
    })
}

fn default_partner(canon: &str) -> Option<&'static str> {
    Some(match canon {
        "mm" => "in",
        "cm" => "in",
        "m" => "ft",
        "km" => "mi",
        "in" => "cm",
        "ft" => "m",
        "yd" => "m",
        "mi" => "km",
        "mg" => "g",
        "g" => "oz",
        "kg" => "lb",
        "oz" => "g",
        "lb" => "kg",
        "ml" => "floz",
        "l" => "gal",
        "floz" => "ml",
        "gal" => "l",
        "b" => "kb",
        "kb" => "mb",
        "mb" => "gb",
        "gb" => "tb",
        "tb" => "gb",
        "Kb" => "b",
        "Mb" => "Kb",
        "Gb" => "Mb",
        "Tb" => "Gb",
        "ms" => "s",
        "s" => "min",
        "min" => "h",
        "h" => "d",
        "d" => "h",
        "wk" => "d",
        "c" => "f",
        "f" => "c",
        "k" => "c",
        _ => return None,
    })
}
fn category_base(cat: &str) -> &'static str {
    match cat {
        "length" => "m",
        "mass" => "kg",
        "volume" => "l",
        "data" => "b",
        "time" => "s",
        "temp" => "c",
        _ => "m",
    }
}
fn parse_unit_query(q: &str) -> Option<(f64, String, Option<String>)> {
    let s = q.trim();
    if s.is_empty() {
        return None;
    }
    // Try "<amount><unit> [to|in target]" or "<amount> <unit> [to|in target]"
    // Split by whitespace
    let toks: Vec<&str> = s.split_whitespace().collect();
    if toks.is_empty() {
        return None;
    }
    // bare pair: "feet to meters"
    if toks.len() == 3 && is_to_in(toks[1]) {
        let src = toks[0];
        let dst = toks[2];
        if unit_def(src).is_some() && unit_def(dst).is_some() {
            return Some((1.0, src.to_string(), Some(dst.to_string())));
        }
    }
    // amount + unit (+ to/in + target)
    // first token may be amount or amount+unit glued (e.g. 72f, 100km)
    if let Some((amount, unit, rest_idx)) = parse_amount_unit_prefix(&toks) {
        unit_def(&unit)?;
        if rest_idx >= toks.len() {
            return Some((amount, unit, None));
        }
        if rest_idx + 2 == toks.len() && is_to_in(toks[rest_idx]) {
            let dst = toks[rest_idx + 1].to_string();
            if unit_def(&dst).is_some() {
                return Some((amount, unit, Some(dst)));
            }
        }
        if rest_idx + 1 == toks.len() {
            // maybe just target without to (not in python) - skip
        }
        return None;
    }
    None
}

fn is_to_in(s: &str) -> bool {
    matches!(s.to_ascii_lowercase().as_str(), "to" | "in")
}

fn parse_amount_unit_prefix(toks: &[&str]) -> Option<(f64, String, usize)> {
    if toks.is_empty() {
        return None;
    }
    // try glued: 72f, 100km, 5kg
    let t0 = toks[0];
    if let Some((amt, unit)) = split_amount_unit_glued(t0) {
        if parse_amount(&amt).is_some() && unit_def(&unit).is_some() {
            return Some((parse_amount(&amt)?, unit, 1));
        }
    }
    // try separate: 100 km ...
    let amt = parse_amount(t0)?;
    if toks.len() < 2 {
        return None;
    }
    let unit = toks[1].to_string();
    unit_def(&unit)?;
    Some((amt, unit, 2))
}

fn split_amount_unit_glued(s: &str) -> Option<(String, String)> {
    // split at boundary where prefix is number-like and suffix is letters/°.
    // find last index where amount part still valid? easier: first char index where suffix starts with letter/°
    let mut idx = None;
    for (i, ch) in s.char_indices() {
        if ch.is_ascii_alphabetic() || ch == '°' {
            if i > 0 {
                idx = Some(i);
                break;
            } else {
                return None;
            }
        }
    }
    let idx = idx?;
    let (a, u) = s.split_at(idx);
    if a.is_empty() || u.is_empty() {
        return None;
    }
    // amount part should contain digit
    if !a.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((a.to_string(), u.to_string()))
}

fn unit_result(query: &str) -> Option<Value> {
    let (amount, src_token, dst_token) = parse_unit_query(query)?;
    let src = unit_def(&src_token)?;
    let (converted, dst_disp, src_disp) = if src.category == "temp" {
        let dst = if let Some(ref d) = dst_token {
            unit_def(d)?
        } else {
            unit_def(default_partner(src.canonical)?)?
        };
        if dst.category != "temp" || dst.canonical == src.canonical {
            return None;
        }
        let c = to_celsius(amount, src.canonical);
        let out = from_celsius(c, dst.canonical);
        (out, dst.display.to_string(), src.display.to_string())
    } else {
        let dst = if let Some(ref d) = dst_token {
            unit_def(d)?
        } else {
            let dp = default_partner(src.canonical).unwrap_or(category_base(src.category));
            unit_def(dp)?
        };
        if dst.category != src.category || dst.canonical == src.canonical {
            return None;
        }
        let out = amount * src.factor / dst.factor;
        (out, dst.display.to_string(), src.display.to_string())
    };
    if !converted.is_finite() {
        return None;
    }
    let amount_str = format_number(amount)?;
    let converted_str = format_number(converted)?;
    let full = format!("{amount_str} {src_disp} = {converted_str} {dst_disp}");
    Some(json!({
        "kind": "converter",
        "plugin": "converter",
        "provider": "converter",
        "title": full,
        "subtitle": "Converter · Enter: copy result · Alt+Enter: copy full",
        "icon": "converter.svg",
        "searchBarIcon": "converter.svg",
        "uiSlot": "",
        "payload": {"value": format!("{converted_str} {dst_disp}"), "full": full},
        "actions": []
    }))
}

fn to_celsius(v: f64, u: &str) -> f64 {
    match u {
        "f" => (v - 32.0) * 5.0 / 9.0,
        "k" => v - 273.15,
        _ => v,
    }
}
fn from_celsius(c: f64, u: &str) -> f64 {
    match u {
        "f" => c * 9.0 / 5.0 + 32.0,
        "k" => c + 273.15,
        _ => c,
    }
}

fn currency_result(query: &str, state: &State) -> Option<Value> {
    if !currency_enabled(state) {
        return None;
    }
    let (amount, from_code, to_code_opt) = parse_currency_query(query)?;
    let default_target = state
        .options
        .get("defaultCurrency")
        .and_then(Value::as_str)
        .unwrap_or("USD")
        .to_uppercase();
    let to_code = to_code_opt.unwrap_or_else(|| {
        if from_code == "USD" {
            "IDR".to_string()
        } else {
            default_target
        }
    });
    if to_code == from_code {
        return None;
    }

    ensure_rates(state);
    wait_for_rates(state);
    let (rates, fetched_at) = {
        let st = state.rates.lock().ok()?;
        (st.rates.clone(), st.fetched_at)
    };
    if rates.is_empty() {
        return None;
    }
    let from_rate = *rates.get(&from_code)?;
    let to_rate = *rates.get(&to_code)?;
    if from_rate == 0.0 {
        return None;
    }
    let converted = amount * to_rate / from_rate;
    if !converted.is_finite() {
        return None;
    }
    let converted_str = format_money(converted)?;
    let amount_str = format_number(amount)?;
    let full = format!("{amount_str} {from_code} = {converted_str} {to_code}");
    let stale = if let Some(t) = fetched_at {
        let days = t.elapsed().as_secs_f64() / 86400.0;
        if days > 1.0 {
            format!(" · rates cached {:.0}d ago", days)
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    Some(json!({
        "kind": "converter",
        "plugin": "converter",
        "provider": "converter",
        "title": full,
        "subtitle": format!("Currency{stale} · Enter: copy result · Alt+Enter: copy full"),
        "icon": "converter.svg",
        "searchBarIcon": "converter.svg",
        "uiSlot": "",
        "payload": {"value": format!("{converted_str} {to_code}"), "full": full},
        "actions": []
    }))
}

fn parse_currency_query(q: &str) -> Option<(f64, String, Option<String>)> {
    let s = q.trim();
    let lower = s.to_lowercase();
    let toks: Vec<&str> = lower.split_whitespace().collect();
    if toks.is_empty() {
        return None;
    }
    // bare pair: USD to IDR
    if toks.len() == 3 && is_to_in(toks[1]) {
        let a = code_token(toks[0])?;
        let b = code_token(toks[2])?;
        return Some((1.0, a, Some(b)));
    }
    // amount + code + (to|in + code)?
    // code + amount + (to|in + code)?
    // try amount-first: 1000000 IDR to USD / 50rb IDR
    if let Some((amt, code, rest)) = parse_amount_code_prefix(&lower) {
        let to = parse_to_code(rest.trim());
        return Some((amt, code, to));
    }
    // try code-first: USD 50 to IDR / $50 to IDR
    if let Some((code, amt, rest)) = parse_code_amount_prefix(&lower) {
        let to = parse_to_code(rest.trim());
        return Some((amt, code, to));
    }
    None
}

fn parse_to_code(rest: &str) -> Option<String> {
    let r = rest.trim();
    if r.is_empty() {
        return None;
    }
    let toks: Vec<&str> = r.split_whitespace().collect();
    if toks.len() == 2 && is_to_in(toks[0]) {
        return code_token(toks[1]);
    }
    if toks.len() == 1 {
        return code_token(toks[0]);
    }
    None
}

fn parse_amount_code_prefix(lower: &str) -> Option<(f64, String, String)> {
    // split first token as amount (possibly with suffix) and second as code
    let mut parts = lower.splitn(4, char::is_whitespace);
    let t0 = parts.next()?.trim();
    let t1 = parts.next()?.trim();
    // maybe glued amount+code: 50rbIDR? unlikely, but handle amount+code in one token
    if let Some((amt, code)) = split_amount_code_glued(t0) {
        let rest = lower[t0.len()..].trim().to_string();
        return Some((amt, code, rest));
    }
    let amt = parse_amount(t0)?;
    let code = code_token(t1)?;
    let mut rest2 = lower.trim().to_string();
    if let Some(pos) = rest2.find(t0) {
        rest2 = rest2[pos + t0.len()..].trim().to_string();
    }
    if let Some(pos) = rest2.find(t1) {
        rest2 = rest2[pos + t1.len()..].trim().to_string();
    }
    let _ = parts;
    Some((amt, code, rest2))
}

fn parse_code_amount_prefix(lower: &str) -> Option<(String, f64, String)> {
    // $50, USD 50, rp 50000
    let s = lower.trim();
    // symbol glued: $50, €10
    for (sym, code) in [("$", "USD"), ("€", "EUR"), ("£", "GBP"), ("¥", "JPY")] {
        if let Some(rest) = s.strip_prefix(sym) {
            let rest = rest.trim();
            let (amt_tok, tail) = split_leading_amount(rest)?;
            let amt = parse_amount(amt_tok)?;
            return Some((code.to_string(), amt, tail.to_string()));
        }
    }
    let mut it = s.splitn(3, char::is_whitespace);
    let t0 = it.next()?.trim();
    let t1 = it.next()?.trim();
    let code = code_token(t0)?;
    // amount may be in t1
    if let Some((amt, tail)) =
        split_leading_amount(&(t1.to_string() + " " + it.next().unwrap_or("").trim()))
    {
        let amt = parse_amount(amt)?;
        return Some((code, amt, tail.trim().to_string()));
    }
    let amt = parse_amount(t1)?;
    let rest = s[t0.len()..].trim();
    let rest = rest[t1.len()..].trim().to_string();
    let _ = rest;
    // recompute
    let mut rest2 = s.to_string();
    if let Some(pos) = rest2.find(t0) {
        rest2 = rest2[pos + t0.len()..].trim().to_string();
    }
    if let Some(pos) = rest2.find(t1) {
        rest2 = rest2[pos + t1.len()..].trim().to_string();
    }
    Some((code, amt, rest2))
}

fn split_leading_amount(s: &str) -> Option<(&str, &str)> {
    // amount token at start (digits, separators, suffix rb/ribu/jt/juta/k)
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut end = 0;
    for (i, ch) in s.char_indices() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            end = i + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    // include suffix letters
    let mut end2 = end;
    for (i, ch) in s[end..].char_indices() {
        if ch.is_ascii_alphabetic() {
            end2 = end + i + ch.len_utf8();
        } else {
            break;
        }
    }
    let cand = &s[..end2];
    if parse_amount(cand).is_some() {
        return Some((cand, s[end2..].trim()));
    }
    if parse_amount(&s[..end]).is_some() {
        return Some((&s[..end], s[end..].trim()));
    }
    None
}

fn split_amount_code_glued(s: &str) -> Option<(f64, String)> {
    // e.g. 50rbidr not expected; but 50usd maybe
    let (amt, tail) = split_leading_amount(s)?;
    let amt = parse_amount(amt)?;
    let code = code_token(tail.trim())?;
    Some((amt, code))
}

fn code_token(tok: &str) -> Option<String> {
    let t = tok.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    match t.as_str() {
        "$" => return Some("USD".to_string()),
        "€" => return Some("EUR".to_string()),
        "£" => return Some("GBP".to_string()),
        "¥" => return Some("JPY".to_string()),
        "rp" => return Some("IDR".to_string()),
        _ => {}
    }
    let up = t.to_uppercase();
    if up.len() == 3
        && up.chars().all(|c| c.is_ascii_alphabetic())
        && COMMON_CODES.contains(&up.as_str())
    {
        return Some(up);
    }
    // allow known from rates? not available here; common list is enough
    None
}

const COMMON_CODES: &[&str] = &[
    "USD", "IDR", "EUR", "GBP", "JPY", "AUD", "SGD", "MYR", "THB", "CNY", "KRW", "INR", "CAD",
    "CHF", "NZD", "HKD", "AED", "SAR", "QAR", "PHP", "VND", "TWD", "PLN", "SEK", "NOK", "DKK",
    "TRY", "ZAR",
];

fn copy_to_clipboard(text: &str) -> bool {
    let mut tools: Vec<(&str, Vec<&str>)> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tools.push(("wl-copy", Vec::new()));
    }
    tools.push(("xclip", vec!["-selection", "clipboard"]));
    tools.push(("xsel", vec!["--clipboard", "--input"]));
    for (bin, args) in tools {
        let mut child = match Command::new(bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(mut stdin) = child.stdin.take() {
            if stdin.write_all(text.as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(_) => break false,
            }
        };
        if ok {
            return true;
        }
    }
    false
}
