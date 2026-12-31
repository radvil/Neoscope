use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    busctl_checked: bool,
    busctl_available: bool,
    last_query: String,
    last_at: Option<Instant>,
    last_matches: Vec<Value>,
    // Plugin-local MRU: most-recently-blurred windows first (based on
    // activations done through this plugin only). Not global Alt-Tab history;
    // resets when plugin process restarts.
    mru: Vec<String>,
    last_activated: Option<String>,
}

fn main() {
    let mut state = State::default();
    run_plugin(|req| handle(req, &mut state));
}

fn handle(req: &Request, state: &mut State) -> Response {
    state.command_remainder = req
        .params
        .get("remainder")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    if let Some(arr) = req.params.get("prefixes").and_then(Value::as_array) {
        state.prefixes = arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
    }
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
            if ok {
                let mru_enabled = state
                    .options
                    .get("mru")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if mru_enabled {
                    // The previously activated window becomes the most recently
                    // blurred one (top of list on next /w).
                    if let Some(prev) = state.last_activated.clone() {
                        if prev != id {
                            touch_mru(&mut state.mru, &prev);
                        }
                    }
                    // Current window should not stay at top.
                    state.mru.retain(|x| x != &id);
                    state.last_activated = Some(id);
                }
            }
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

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.to_string());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes)
}

fn search(query: &str, state: &mut State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
        return vec![];
    };
    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(8)
        .max(1) as usize;
    let mru_enabled = state
        .options
        .get("mru")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut matches = match_windows(&rest, state);
    if mru_enabled {
        sort_by_mru(&mut matches, &state.mru, state.last_activated.as_deref());
    }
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

fn touch_mru(mru: &mut Vec<String>, id: &str) {
    if id.is_empty() {
        return;
    }
    mru.retain(|x| x != id);
    mru.insert(0, id.to_string());
    if mru.len() > 64 {
        mru.truncate(64);
    }
}

fn sort_by_mru(matches: &mut [Value], mru: &[String], last_activated: Option<&str>) {
    use std::collections::HashMap;
    let rank: HashMap<&str, usize> = mru
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    // Stable sort: most-recently-blurred MRU windows first, then unknowns in
    // original WindowsRunner order, then currently-active window last.
    matches.sort_by_key(|m| {
        let id = m.get("id").and_then(Value::as_str).unwrap_or("");
        if Some(id) == last_activated {
            return usize::MAX;
        }
        rank.get(id).copied().unwrap_or(usize::MAX / 2)
    });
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
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_titles: HashSet<String> = HashSet::new();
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
        let subtext = arr
            .get(5)
            .and_then(Value::as_object)
            .and_then(|p| p.get("subtext"))
            .and_then(Value::as_object)
            .and_then(|o| o.get("data"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if id.is_empty() || text.trim().is_empty() {
            continue;
        }
        // WindowsRunner also returns virtual desktops ("Switch to desktop ...", ids like "8_*").
        // This plugin is for active windows only.
        let sub_l = subtext.to_lowercase();
        if sub_l.starts_with("switch to desktop") || id.starts_with("8_") {
            continue;
        }
        let lower = text.to_lowercase();
        let (_, app) = split_title(&text);
        if lower.contains("neoscope-gui")
            || app.eq_ignore_ascii_case("neoscope")
            || app.eq_ignore_ascii_case("neoscope-gui")
        {
            continue;
        }
        if !seen_ids.insert(id.clone()) || !seen_titles.insert(text.clone()) {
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
