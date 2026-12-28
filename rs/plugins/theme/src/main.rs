use std::io::{self, BufRead, Write};

use neoscope_core::config::{load_user_map, save_user_map, Config};
use neoscope_core::palette::load_theme_registry;
use neoscope_core::paths::config_path;
use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Map, Value};

#[derive(Default)]
struct State {
    options: Value,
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
            Response::ok(req.id, json!({"items": search(query, &state.options)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let result = activate(&payload);
            Response::ok(req.id, result)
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
    if matches!(lowered.as_str(), "/theme" | "/themes") {
        return Some(String::new());
    }
    for prefix in ["/theme ", "/themes ", "/theme:", "/themes:"] {
        if lowered.starts_with(prefix) {
            return Some(q[prefix.len()..].trim().to_string());
        }
    }
    None
}

fn search(query: &str, options: &Value) -> Vec<Value> {
    let Some(rest) = extract(query) else {
        return vec![];
    };
    let limit = options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(12)
        .max(1) as usize;
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    let cfg = Config::load();
    let active = cfg.active_colorscheme.to_lowercase();
    let follow = cfg.follow_system;

    let mut results: Vec<Value> = Vec::new();

    // Follow system option (always available, like python plugin)
    let follow_label = "Follow system colors (kdeglobals)";
    let follow_hay = follow_label.to_lowercase();
    if terms.is_empty()
        || terms.iter().all(|t| follow_hay.contains(t))
        || terms
            .iter()
            .any(|t| "system".contains(t) || "follow".contains(t))
    {
        results.push(json!({
            "kind": "theme",
            "plugin": "theme",
            "provider": "theme",
            "title": follow_label,
            "subtitle": "Use KDE system colors",
            "icon": "preferences-desktop-color",
            "searchBarIcon": "preferences-desktop-color",
            "uiSlot": "",
            "badge": if follow { "active" } else { "" },
            "payload": {"action": "follow-system"},
            "actions": []
        }));
    }

    let themes = load_theme_registry(&cfg);
    for (key, palette) in &themes {
        let name = if palette.name.trim().is_empty() {
            key.clone()
        } else {
            palette.name.clone()
        };
        let hay = format!("{} {}", name.to_lowercase(), key.to_lowercase());
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let is_active = !follow && (key.to_lowercase() == active || name.to_lowercase() == active);
        let source_plugin = palette
            .extra
            .get("sourcePlugin")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let badge = if is_active {
            "active".to_string()
        } else if source_plugin.is_empty() {
            "builtin".to_string()
        } else {
            "theme-pack".to_string()
        };
        let mut subtitle = "Enter: apply colorscheme".to_string();
        if !source_plugin.is_empty() {
            subtitle.push_str(&format!(" · {source_plugin}"));
        }
        results.push(json!({
            "kind": "theme",
            "plugin": "theme",
            "provider": "theme",
            "title": name,
            "subtitle": subtitle,
            "icon": "preferences-desktop-color",
            "searchBarIcon": "preferences-desktop-color",
            "uiSlot": "",
            "badge": badge,
            "payload": {"action": "set-colorscheme", "name": key},
            "actions": []
        }));
        if results.len() >= limit {
            break;
        }
    }

    // Ensure follow-system item doesn't push out everything when limit small; but simple is ok.
    results.truncate(limit);
    results
}

fn activate(payload: &Value) -> Value {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let path = config_path();
    let mut map: Map<String, Value> = match load_user_map(&path) {
        Ok(m) => m,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    match action {
        "follow-system" => {
            map.insert("followSystem".to_string(), Value::Bool(true));
            match save_user_map(&path, &map) {
                Ok(()) => json!({"ok": true, "action": "follow-system"}),
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "set-colorscheme" => {
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return json!({"ok": false, "error": "missing name"});
            }
            // Only allow known colorschemes (builtins + discovered theme packs).
            let cfg = Config::load();
            let themes = load_theme_registry(&cfg);
            if !themes.contains_key(&name.to_lowercase()) {
                return json!({"ok": false, "error": "unknown colorscheme"});
            }
            map.insert("followSystem".to_string(), Value::Bool(false));
            map.insert("activeColorscheme".to_string(), Value::String(name));
            match save_user_map(&path, &map) {
                Ok(()) => json!({"ok": true, "action": "set-colorscheme"}),
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        _ => json!({"ok": false, "error": "unknown action"}),
    }
}
