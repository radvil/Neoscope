use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Default)]
struct Entry {
    id: i64,
    preview: String,
}

#[derive(Default)]
struct State {
    options: Value,
    cache_at: Option<Instant>,
    cache: Vec<Entry>,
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
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ok = activate(&payload, secondary);
            Response::ok(req.id, json!({"ok": ok}))
        }
        "action" => {
            let action = req
                .params
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            if action != "delete" {
                return Response::ok(req.id, json!({"handled": false}));
            }
            let ok = delete_entry(&payload);
            if ok {
                state.cache_at = None;
            }
            Response::ok(req.id, json!({"handled": ok}))
        }
        "clear_cache" => {
            let bytes = clear_cache_wipe();
            state.cache.clear();
            state.cache_at = None;
            Response::ok(req.id, json!({"ok": true, "bytes": bytes}))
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
    // Slash-command convention (DF-1): /clip, /cp (and args).
    if lowered == "/clip" || lowered == "/cp" {
        return Some(String::new());
    }
    if lowered.starts_with("/clip ") || lowered.starts_with("/clip:") {
        return Some(
            q["/clip".len()..]
                .trim_start_matches([' ', ':'])
                .trim()
                .to_string(),
        );
    }
    if lowered.starts_with("/cp ") || lowered.starts_with("/cp:") {
        return Some(
            q["/cp".len()..]
                .trim_start_matches([' ', ':'])
                .trim()
                .to_string(),
        );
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
        .unwrap_or(12)
        .max(1) as usize;
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    refresh_cache(state);
    let mut out = Vec::new();
    for e in &state.cache {
        let hay = e.preview.to_lowercase();
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        out.push(json!({
            "kind": "clipboard",
            "plugin": "clipboard",
            "provider": "clipboard",
            "title": e.preview,
            "subtitle": "Clipboard · Enter: copy entry · Alt+Enter: copy preview · Ctrl+D: delete",
            "icon": "clipboard.svg",
            "searchBarIcon": "clipboard.svg",
            "uiSlot": "",
            "payload": {"id": e.id, "preview": e.preview},
            "actions": [{"name":"delete","label":"Delete entry"}]
        }));
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn refresh_cache(state: &mut State) {
    if let Some(at) = state.cache_at {
        if at.elapsed() < Duration::from_millis(500) {
            return;
        }
    }
    state.cache = list_entries();
    state.cache_at = Some(Instant::now());
}

fn which(bin: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let c = dir.join(bin);
        if c.is_file() {
            return Some(c.to_string_lossy().to_string());
        }
    }
    None
}

fn cliphist_bin() -> Option<String> {
    which("cliphist")
}

fn list_entries() -> Vec<Entry> {
    let Some(bin) = cliphist_bin() else {
        return vec![];
    };
    let out = match Command::new(bin).arg("list").stdin(Stdio::null()).output() {
        Ok(o) => o,
        Err(_) => return vec![],
    };
    if !out.status.success() {
        return vec![];
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut entries = Vec::new();
    for line in text.lines() {
        let Some((id_s, preview)) = line.split_once('\t') else {
            continue;
        };
        let preview = preview.trim();
        if preview.is_empty() {
            continue;
        }
        if preview.starts_with("[[ binary data") {
            continue;
        }
        let Ok(id) = id_s.trim().parse::<i64>() else {
            continue;
        };
        entries.push(Entry {
            id,
            preview: preview.to_string(),
        });
    }
    entries
}

fn activate(payload: &Value, secondary: bool) -> bool {
    if secondary {
        let preview = payload
            .get("preview")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if preview.is_empty() {
            return false;
        }
        return copy_bytes(preview.as_bytes());
    }
    let Some(id) = payload.get("id").and_then(Value::as_i64) else {
        return false;
    };
    let Some(bin) = cliphist_bin() else {
        return false;
    };
    let out = match Command::new(bin)
        .args(["decode", &id.to_string()])
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) => o,
        Err(_) => return false,
    };
    if !out.status.success() || out.stdout.is_empty() {
        return false;
    }
    copy_bytes(&out.stdout)
}

fn copy_bytes(data: &[u8]) -> bool {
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
            if stdin.write_all(data).is_err() {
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

fn delete_entry(payload: &Value) -> bool {
    // Real destructive action on clipboard history. Implemented for parity;
    // do not test on real history.
    let Some(id) = payload.get("id").and_then(Value::as_i64) else {
        return false;
    };
    let Some(bin) = cliphist_bin() else {
        return false;
    };
    let mut child = match Command::new(bin)
        .arg("delete")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{id}\n").as_bytes());
    }
    match child.wait() {
        Ok(s) => s.success(),
        Err(_) => false,
    }
}

fn clear_cache_wipe() -> u64 {
    // Real destructive action (cliphist wipe). Implemented for parity;
    // do not test on real history.
    let db_path = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".cache"))
                .unwrap_or_else(|| std::path::PathBuf::from(".cache"))
        })
        .join("cliphist")
        .join("db");
    let size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    if let Some(bin) = cliphist_bin() {
        let _ = Command::new(bin)
            .arg("wipe")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    size
}
