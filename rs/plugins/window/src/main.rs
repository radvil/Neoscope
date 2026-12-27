use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

#[derive(Default)]
struct State {
    options: Value,
    busctl_checked: bool,
    busctl_available: bool,
    last_query: String,
    last_at: Option<Instant>,
    last_matches: Vec<Value>,
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut state = State::default();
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
            Response::ok(req.id, json!({"items": search(query, state)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let id = payload
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing id"}));
            }
            let ok = activate_window(&id);
            Response::ok(req.id, json!({"ok": ok}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn extract(query: &str) -> Option<String> {
    let q = query.trim();
    let lowered = q.to_lowercase();
    if matches!(lowered.as_str(), "/w" | "/win" | "/window") {
        return Some(String::new());
    }
    for prefix in ["/w ", "/win ", "/window ", "/win:", "/window:", "/w:"] {
        if lowered.starts_with(prefix) {
            return Some(q[prefix.len()..].trim().to_string());
        }
    }
    None
}

fn search(query: &str, state: &mut State) -> Vec<Value> {
    let Some(rest) = extract(query) else {
        return vec![];
    };
    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(8)
        .max(1) as usize;
    let matches = match_windows(&rest, state);
    let mut out = Vec::new();
    for m in matches.into_iter().take(limit) {
        let match_id = m
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let text = m
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if match_id.is_empty() || text.trim().is_empty() {
            continue;
        }
        let (title, app) = split_title(&text);
        let subtitle = if app.is_empty() {
            "Window · Enter: focus".to_string()
        } else {
            format!("{app} · Window · Enter: focus")
        };
        out.push(json!({
            "kind": "window",
            "plugin": "window",
            "provider": "window",
            "title": title,
            "subtitle": subtitle,
            "icon": "window.svg",
            "searchBarIcon": "window.svg",
            "uiSlot": "",
            "payload": {"id": match_id},
            "actions": []
        }));
    }
    out
}

fn split_title(text: &str) -> (String, String) {
    if let Some((left, right)) = text.rsplit_once(" - ") {
        let title = left.trim();
        let app = right.trim();
        if !title.is_empty() {
            return (title.to_string(), app.to_string());
        }
    }
    (text.trim().to_string(), String::new())
}

fn busctl_available(state: &mut State) -> bool {
    if state.busctl_checked {
        return state.busctl_available;
    }
    state.busctl_checked = true;
    state.busctl_available = Command::new("busctl")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    state.busctl_available
}

fn match_windows(query: &str, state: &mut State) -> Vec<Value> {
    if let Some(last_at) = state.last_at {
        if state.last_query == query && last_at.elapsed() < Duration::from_millis(500) {
            return state.last_matches.clone();
        }
    }
    if !busctl_available(state) {
        return vec![];
    }
    let out = match Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "call",
            "org.kde.KWin",
            "/WindowsRunner",
            "org.kde.krunner1",
            "Match",
            "s",
            query,
        ])
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) => o,
        Err(_) => return vec![],
    };
    if !out.status.success() {
        return vec![];
    }
    let payload: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let entries = payload
        .get("data")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut matches = Vec::new();
    for e in entries {
        let Some(arr) = e.as_array() else {
            continue;
        };
        if arr.len() < 2 {
            continue;
        }
        let id = arr
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let text = arr.get(1).and_then(Value::as_str).unwrap_or("").to_string();
        if id.is_empty() || text.trim().is_empty() {
            continue;
        }
        matches.push(json!({"id": id, "text": text}));
    }
    state.last_query = query.to_string();
    state.last_at = Some(Instant::now());
    state.last_matches = matches.clone();
    matches
}

fn activate_window(id: &str) -> bool {
    let status = match Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.kde.KWin",
            "/WindowsRunner",
            "org.kde.krunner1",
            "Run",
            "ss",
            id,
            "",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(s) => s,
        Err(_) => return false,
    };
    status.success()
}
