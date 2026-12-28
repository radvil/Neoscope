use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
struct Rgba {
    r: u8,
    g: u8,
    b: u8,
    a: f64,
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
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
        let resp = handle(&req);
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

fn handle(req: &Request) -> Response {
    match req.method.as_str() {
        "init" => Response::ok(req.id, json!({"ready": true})),
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(req.id, json!({"items": search(query)}))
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
            let full = payload
                .get("full")
                .and_then(Value::as_str)
                .unwrap_or(&value)
                .to_string();
            if value.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error":"missing value"}));
            }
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

fn search(query: &str) -> Vec<Value> {
    let Some(c) = parse_color(query) else {
        return vec![];
    };
    let formats = formats(c);
    let full = formats
        .iter()
        .map(|(_, v)| v.clone())
        .collect::<Vec<_>>()
        .join("\n");
    let swatch = swatch_path(c).unwrap_or_else(|| "palette.svg".to_string());
    formats
        .into_iter()
        .map(|(label, value)| {
            json!({
                "kind": "color",
                "plugin": "color",
                "provider": "color",
                "title": value,
                "subtitle": format!("{label} · Enter: copy · Alt+Enter: copy all formats"),
                "icon": swatch,
                "searchBarIcon": swatch,
                "uiSlot": "",
                "payload": {"value": value, "full": full},
                "actions": []
            })
        })
        .collect()
}

fn clamp8(v: f64) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn alpha_byte(a: f64) -> u8 {
    (a * 255.0).round().clamp(0.0, 255.0) as u8
}

fn fmt_alpha(a: f64) -> String {
    // like python format(round(a,3), 'g') roughly
    let v = (a * 1000.0).round() / 1000.0;
    let mut s = format!("{v}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s.is_empty() {
        "0".to_string()
    } else {
        s
    }
}

fn parse_color(query: &str) -> Option<Rgba> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || q.starts_with('/') {
        return None;
    }
    if let Some(c) = named(&q) {
        return Some(c);
    }
    if let Some(hex) = q.strip_prefix('#') {
        return parse_hex(hex);
    }
    if q.starts_with("rgb(") || q.starts_with("rgba(") {
        return parse_rgb_func(&q);
    }
    if q.starts_with("hsl(")
        || q.starts_with("hsla(")
        || q.starts_with("hsv(")
        || q.starts_with("hsb(")
    {
        return parse_hsl_hsv_func(&q);
    }
    None
}

fn named(name: &str) -> Option<Rgba> {
    let (r, g, b, a) = match name {
        "black" => (0, 0, 0, 1.0),
        "white" => (255, 255, 255, 1.0),
        "red" => (255, 0, 0, 1.0),
        "green" => (0, 128, 0, 1.0),
        "lime" => (0, 255, 0, 1.0),
        "blue" => (0, 0, 255, 1.0),
        "yellow" => (255, 255, 0, 1.0),
        "cyan" | "aqua" => (0, 255, 255, 1.0),
        "magenta" | "fuchsia" => (255, 0, 255, 1.0),
        "orange" => (255, 165, 0, 1.0),
        "purple" => (128, 0, 128, 1.0),
        "pink" => (255, 192, 203, 1.0),
        "brown" => (165, 42, 42, 1.0),
        "gray" | "grey" => (128, 128, 128, 1.0),
        "silver" => (192, 192, 192, 1.0),
        "gold" => (255, 215, 0, 1.0),
        "navy" => (0, 0, 128, 1.0),
        "teal" => (0, 128, 128, 1.0),
        "maroon" => (128, 0, 0, 1.0),
        "olive" => (128, 128, 0, 1.0),
        "transparent" => (0, 0, 0, 0.0),
        _ => return None,
    };
    Some(Rgba { r, g, b, a })
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let chars: Vec<char> = hex.chars().collect();
    let valid = chars.iter().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return None;
    }
    let vals: Vec<u8> = match chars.len() {
        3 | 4 => chars
            .iter()
            .map(|c| u8::from_str_radix(&format!("{c}{c}"), 16).ok())
            .collect::<Option<Vec<_>>>()?,
        6 | 8 => {
            let mut out = Vec::new();
            let mut i = 0;
            while i < chars.len() {
                out.push(u8::from_str_radix(&hex[i..i + 2], 16).ok()?);
                i += 2;
            }
            out
        }
        _ => return None,
    };
    let a = if vals.len() == 4 {
        vals[3] as f64 / 255.0
    } else {
        1.0
    };
    Some(Rgba {
        r: vals[0],
        g: vals[1],
        b: vals[2],
        a,
    })
}

fn parse_channel(token: &str) -> Option<u8> {
    let t = token.trim();
    if let Some(p) = t.strip_suffix('%') {
        let v: f64 = p.trim().parse().ok()?;
        return Some(clamp8(v * 255.0 / 100.0));
    }
    let v: f64 = t.parse().ok()?;
    Some(clamp8(v))
}

fn parse_alpha(token: Option<&str>) -> Option<f64> {
    let Some(t) = token else {
        return Some(1.0);
    };
    let t = t.trim();
    if t.is_empty() {
        return Some(1.0);
    }
    if let Some(p) = t.strip_suffix('%') {
        let v: f64 = p.trim().parse().ok()?;
        return Some((v / 100.0).clamp(0.0, 1.0));
    }
    let v: f64 = t.parse().ok()?;
    Some(v.clamp(0.0, 1.0))
}

fn split_func_args(s: &str) -> Option<(String, Vec<String>)> {
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    if close <= open {
        return None;
    }
    let name = s[..open].trim().to_lowercase();
    let inner = &s[open + 1..close];
    let args: Vec<String> = inner
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    Some((name, args))
}

fn parse_rgb_func(q: &str) -> Option<Rgba> {
    let (name, args) = split_func_args(q)?;
    if name != "rgb" && name != "rgba" {
        return None;
    }
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let r = parse_channel(&args[0])?;
    let g = parse_channel(&args[1])?;
    let b = parse_channel(&args[2])?;
    let a = parse_alpha(args.get(3).map(|s| s.as_str()))?;
    Some(Rgba { r, g, b, a })
}

fn parse_hsl_hsv_func(q: &str) -> Option<Rgba> {
    let (name, args) = split_func_args(q)?;
    if !matches!(name.as_str(), "hsl" | "hsla" | "hsv" | "hsb") {
        return None;
    }
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let hue_raw = args[0].trim().trim_end_matches("deg");
    let hue: f64 = hue_raw.parse().ok()?;
    let hue = ((hue % 360.0) + 360.0) % 360.0;
    let s = parse_percent(&args[1])?;
    let third = parse_percent(&args[2])?;
    let a = parse_alpha(args.get(3).map(|x| x.as_str()))?;
    let (r, g, b) = if name == "hsl" || name == "hsla" {
        hsl_to_rgb(hue / 360.0, s, third)
    } else {
        hsv_to_rgb(hue / 360.0, s, third)
    };
    Some(Rgba {
        r: clamp8(r * 255.0),
        g: clamp8(g * 255.0),
        b: clamp8(b * 255.0),
        a,
    })
}

fn parse_percent(token: &str) -> Option<f64> {
    let t = token.trim().strip_suffix('%')?;
    let v: f64 = t.trim().parse().ok()?;
    Some((v / 100.0).clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    // h,s,l in 0..1
    if s == 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    (
        hue_to_rgb(p, q, h + 1.0 / 3.0),
        hue_to_rgb(p, q, h),
        hue_to_rgb(p, q, h - 1.0 / 3.0),
    )
}

fn hue_to_rgb(p: f64, q: f64, mut t: f64) -> f64 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (v, v, v);
    }
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match (i as i64).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < f64::EPSILON {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < f64::EPSILON {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let s = if max == 0.0 { 0.0 } else { d / max };
    let h = if d.abs() < f64::EPSILON {
        0.0
    } else if (max - rf).abs() < f64::EPSILON {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) / 6.0
    } else if (max - gf).abs() < f64::EPSILON {
        ((bf - rf) / d + 2.0) / 6.0
    } else {
        ((rf - gf) / d + 4.0) / 6.0
    };
    (h, s, max)
}

fn formats(c: Rgba) -> Vec<(String, String)> {
    let alpha = alpha_byte(c.a);
    let hex = if c.a < 1.0 {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, alpha)
    } else {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    };
    let rgb = if c.a < 1.0 {
        format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, fmt_alpha(c.a))
    } else {
        format!("rgb({}, {}, {})", c.r, c.g, c.b)
    };
    let (h, s, l) = rgb_to_hsl(c.r, c.g, c.b);
    let hue = ((h * 360.0).round() as i64).rem_euclid(360);
    let hsl = if c.a < 1.0 {
        format!(
            "hsla({}, {}%, {}%, {})",
            hue,
            (s * 100.0).round() as i64,
            (l * 100.0).round() as i64,
            fmt_alpha(c.a)
        )
    } else {
        format!(
            "hsl({}, {}%, {}%)",
            hue,
            (s * 100.0).round() as i64,
            (l * 100.0).round() as i64
        )
    };
    let (hv, sv, vv) = rgb_to_hsv(c.r, c.g, c.b);
    let hue_v = ((hv * 360.0).round() as i64).rem_euclid(360);
    let hsv = if c.a < 1.0 {
        format!(
            "hsv({}, {}%, {}%, {})",
            hue_v,
            (sv * 100.0).round() as i64,
            (vv * 100.0).round() as i64,
            fmt_alpha(c.a)
        )
    } else {
        format!(
            "hsv({}, {}%, {}%)",
            hue_v,
            (sv * 100.0).round() as i64,
            (vv * 100.0).round() as i64
        )
    };
    vec![
        ("HEX".to_string(), hex),
        ("RGB".to_string(), rgb),
        ("HSL".to_string(), hsl),
        ("HSV".to_string(), hsv),
    ]
}

fn swatch_path(c: Rgba) -> Option<String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", libc_uid())));
    let cache = runtime.join("neoscope-color-swatches");
    let name = format!(
        "{:02x}{:02x}{:02x}{:02x}.svg",
        c.r,
        c.g,
        c.b,
        alpha_byte(c.a)
    );
    let path = cache.join(name);
    if path.exists() {
        return Some(path.to_string_lossy().to_string());
    }
    let opacity = if c.a < 1.0 {
        format!(" fill-opacity=\"{}\"", fmt_alpha(c.a))
    } else {
        String::new()
    };
    let mut squares = String::new();
    for row in 0..4 {
        for col in 0..4 {
            if (row + col) % 2 == 0 {
                squares.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"12\" height=\"12\"/>",
                    col * 12,
                    row * 12
                ));
            }
        }
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 48\"><g fill=\"#cccccc\">{squares}</g><rect width=\"48\" height=\"48\" fill=\"#{:02X}{:02X}{:02X}\"{opacity}/></svg>",
        c.r, c.g, c.b
    );
    if std::fs::create_dir_all(&cache).is_err() {
        return None;
    }
    if std::fs::write(&path, svg).is_err() {
        return None;
    }
    Some(path.to_string_lossy().to_string())
}

fn libc_uid() -> u32 {
    // avoid libc dependency; /proc is linux-only but fine here
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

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
