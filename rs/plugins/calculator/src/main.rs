use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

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
            if value.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing value"}));
            }
            let text = if secondary {
                let expr = payload
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if expr.is_empty() {
                    value.clone()
                } else {
                    format!("{expr} = {value}")
                }
            } else {
                value.clone()
            };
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
    let q = query.trim();
    if q.starts_with('/') {
        return vec![];
    }
    let (expr, explicit) = extract(query);
    if expr.is_empty() || expr.len() > 200 {
        return vec![];
    }
    if !explicit && !looks_like_math(&expr) {
        return vec![];
    }
    let Some(value) = evaluate(&expr) else {
        return vec![];
    };
    let Some(formatted) = format_number(value) else {
        return vec![];
    };
    vec![json!({
        "kind": "calc",
        "plugin": "calculator",
        "provider": "calculator",
        "title": format!("= {formatted}"),
        "subtitle": format!("{expr} · Enter: copy result · Alt+Enter: copy expression + result"),
        "icon": "calculator.svg",
        "searchBarIcon": "",
        "uiSlot": "",
        "payload": {"expression": expr, "value": formatted},
        "actions": []
    })]
}

fn extract(query: &str) -> (String, bool) {
    let q = query.trim();
    if let Some(rest) = q.strip_prefix('=') {
        return (rest.trim().to_string(), true);
    }
    let lower = q.to_lowercase();
    if lower.starts_with("calc ") {
        return (q[5..].trim().to_string(), true);
    }
    (q.to_string(), false)
}

fn looks_like_math(expr: &str) -> bool {
    if expr.chars().any(|c| "+-*/%^×÷".contains(c)) {
        // avoid treating plain negative number as "math" in implicit mode? python did include '-'
        // but python also required operator/function; "-5" contains '-' so python would treat as math
        // and evaluate. That's acceptable.
        return true;
    }
    let lowered = expr.to_lowercase();
    for name in [
        "sqrt(", "sin(", "cos(", "tan(", "asin(", "acos(", "atan(", "atan2(", "sinh(", "cosh(",
        "tanh(", "ln(", "log(", "log10(", "log2(", "exp(", "abs(", "round(", "ceil(", "floor(",
        "min(", "max(",
    ] {
        if lowered.contains(name) {
            return true;
        }
    }
    false
}

fn evaluate(expr: &str) -> Option<f64> {
    let normalized = expr
        .to_lowercase()
        .replace('^', "**")
        .replace('×', "*")
        .replace('÷', "/");
    let tokens = tokenize(&normalized)?;
    if tokens.is_empty() || tokens.len() > 200 {
        return None;
    }
    let mut p = Parser::new(&tokens);
    let value = p.parse_expr()?;
    if !p.is_end() {
        return None;
    }
    if !value.is_finite() {
        return None;
    }
    Some(value)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
    StarStar,
    LParen,
    RParen,
    Comma,
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let n: f64 = num_str.parse().ok()?;
            out.push(Tok::Num(n));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            out.push(Tok::Ident(ident));
            continue;
        }
        match c {
            '+' | '-' | '/' | '%' | '(' | ')' | ',' => {
                out.push(match c {
                    '(' => Tok::LParen,
                    ')' => Tok::RParen,
                    ',' => Tok::Comma,
                    _ => Tok::Op(c),
                });
                i += 1;
            }
            '*' => {
                if i + 1 < chars.len() && chars[i + 1] == '*' {
                    out.push(Tok::StarStar);
                    i += 2;
                } else {
                    out.push(Tok::Op('*'));
                    i += 1;
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Tok]) -> Self {
        Self { toks, pos: 0 }
    }
    fn is_end(&self) -> bool {
        self.pos >= self.toks.len()
    }
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }
    fn bump(&mut self) -> Option<&'a Tok> {
        let t = self.toks.get(self.pos)?;
        self.pos += 1;
        Some(t)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        loop {
            match self.peek() {
                Some(Tok::Op('+')) => {
                    self.bump();
                    left += self.parse_term()?;
                }
                Some(Tok::Op('-')) => {
                    self.bump();
                    left -= self.parse_term()?;
                }
                _ => break,
            }
            if !left.is_finite() {
                return None;
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        loop {
            match self.peek() {
                Some(Tok::Op('*')) => {
                    self.bump();
                    left *= self.parse_power()?;
                }
                Some(Tok::Op('/')) => {
                    self.bump();
                    let r = self.parse_power()?;
                    if r == 0.0 {
                        return None;
                    }
                    left /= r;
                }
                Some(Tok::Op('%')) => {
                    self.bump();
                    let r = self.parse_power()?;
                    if r == 0.0 {
                        return None;
                    }
                    left %= r;
                }
                _ => break,
            }
            if !left.is_finite() {
                return None;
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let left = self.parse_unary()?;
        if matches!(self.peek(), Some(Tok::StarStar)) {
            self.bump();
            let right = self.parse_power()?; // right associative
            if right.abs() > 64.0 {
                return None;
            }
            let v = left.powf(right);
            if !v.is_finite() {
                return None;
            }
            return Some(v);
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.bump();
                Some(-self.parse_unary()?)
            }
            Some(Tok::Op('+')) => {
                self.bump();
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()?.clone() {
            Tok::Num(n) => {
                self.bump();
                Some(n)
            }
            Tok::Ident(name) => {
                self.bump();
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "tau" => Some(std::f64::consts::TAU),
                    "e" => Some(std::f64::consts::E),
                    _ => {
                        if matches!(self.peek(), Some(Tok::LParen)) {
                            self.bump();
                            let mut args = Vec::new();
                            if !matches!(self.peek(), Some(Tok::RParen)) {
                                loop {
                                    args.push(self.parse_expr()?);
                                    if matches!(self.peek(), Some(Tok::Comma)) {
                                        self.bump();
                                        continue;
                                    }
                                    break;
                                }
                            }
                            match self.bump()? {
                                Tok::RParen => {}
                                _ => return None,
                            }
                            call_func(&name, &args)
                        } else {
                            None
                        }
                    }
                }
            }
            Tok::LParen => {
                self.bump();
                let v = self.parse_expr()?;
                match self.bump()? {
                    Tok::RParen => Some(v),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

fn call_func(name: &str, args: &[f64]) -> Option<f64> {
    let v = match (name, args) {
        ("sqrt", [x]) => x.sqrt(),
        ("sin", [x]) => x.sin(),
        ("cos", [x]) => x.cos(),
        ("tan", [x]) => x.tan(),
        ("asin", [x]) => x.asin(),
        ("acos", [x]) => x.acos(),
        ("atan", [x]) => x.atan(),
        ("atan2", [y, x]) => y.atan2(*x),
        ("sinh", [x]) => x.sinh(),
        ("cosh", [x]) => x.cosh(),
        ("tanh", [x]) => x.tanh(),
        ("ln" | "log", [x]) => x.ln(),
        ("log10", [x]) => x.log10(),
        ("log2", [x]) => x.log2(),
        ("exp", [x]) => x.exp(),
        ("abs", [x]) => x.abs(),
        ("round", [x]) => x.round(),
        ("ceil", [x]) => x.ceil(),
        ("floor", [x]) => x.floor(),
        ("min", xs) if !xs.is_empty() => xs.iter().copied().fold(f64::INFINITY, f64::min),
        ("max", xs) if !xs.is_empty() => xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        _ => return None,
    };
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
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

fn format_number(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0".to_string());
    }
    if (value.fract() == 0.0) && value.abs() < 1e16 {
        return Some(format!("{}", value as i64));
    }
    // match python's .10g-ish behavior roughly
    let s = format!("{:.10}", value);
    // trim trailing zeros
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() || s == "-0" {
        Some("0".to_string())
    } else {
        Some(s)
    }
}
