use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Default)]
struct Sink {
    id: String,
    name: String,
    title: String,
    state: String,
    mute: bool,
    volume: String,
    tool: String,
}

#[derive(Default)]
struct State {
    options: Value,
    cache_at: Option<Instant>,
    cache: Vec<Sink>,
    default_sink: String,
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
            let ok = activate_sink(&payload, secondary);
            state.cache_at = None;
            Response::ok(req.id, json!({"ok": ok}))
        }
        "action" => {
            let action = req
                .params
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            if action != "mute" {
                return Response::ok(req.id, json!({"handled": false}));
            }
            let ok = toggle_mute(&payload);
            state.cache_at = None;
            Response::ok(req.id, json!({"handled": ok}))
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
    if matches!(lowered.as_str(), "sink" | "audio" | "/sink" | "/audio") {
        return Some(String::new());
    }
    for prefix in [
        "/sink ", "/audio ", "/sink:", "/audio:", "sink ", "audio ", "sink:", "audio:",
    ] {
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
    refresh_cache(state);
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let mut sinks = state.cache.clone();
    let def = state.default_sink.clone();
    sinks.sort_by_key(|s| s.name != def && s.id != def);
    let mut out = Vec::new();
    for sink in sinks {
        let hay = format!("{} {}", sink.title, sink.name).to_lowercase();
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let is_default = sink.name == def || sink.id == def;
        let marker = if is_default { "● default · " } else { "" };
        let mut flags = Vec::new();
        if !sink.state.is_empty() {
            flags.push(sink.state.clone());
        }
        if !sink.volume.is_empty() && sink.volume != "?" {
            flags.push(format!("vol {}", sink.volume));
        }
        if sink.mute {
            flags.push("muted".to_string());
        }
        let flags_s = flags.join(" · ");
        let badge = if is_default {
            "default"
        } else if sink.mute {
            "muted"
        } else {
            ""
        };
        out.push(json!({
            "kind": "audio",
            "plugin": "audio",
            "provider": "audio",
            "title": sink.title,
            "subtitle": format!("{marker}{flags_s} · Enter: switch · Alt+Enter: switch only · Ctrl+D: mute"),
            "icon": "audio.svg",
            "searchBarIcon": "audio.svg",
            "uiSlot": "",
            "badge": badge,
            "payload": {"id": sink.id, "name": sink.name, "tool": sink.tool},
            "actions": [{"name":"mute","label":"Toggle mute"}]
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
    let (sinks, default) = list_sinks();
    state.cache = sinks;
    state.default_sink = default;
    state.cache_at = Some(Instant::now());
}

fn run_cmd(program: &str, args: &[&str]) -> Option<std::process::Output> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
}

fn list_sinks() -> (Vec<Sink>, String) {
    if let Some((sinks, def)) = list_sinks_pactl() {
        return (sinks, def);
    }
    list_sinks_wpctl().unwrap_or_default()
}

fn list_sinks_pactl() -> Option<(Vec<Sink>, String)> {
    let out = run_cmd("pactl", &["-f", "json", "list", "sinks"])?;
    let mut sinks: Vec<Sink> = Vec::new();
    if out.status.success() {
        if let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) {
            if let Some(arr) = v.as_array() {
                for entry in arr {
                    let name = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if name.is_empty() {
                        continue;
                    }
                    let id = entry
                        .get("index")
                        .map(|x| {
                            if let Some(n) = x.as_i64() {
                                n.to_string()
                            } else {
                                x.to_string().trim_matches('"').to_string()
                            }
                        })
                        .unwrap_or_default();
                    let title = entry
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or(&name)
                        .to_string();
                    let state = entry
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase();
                    let mute = entry.get("mute").and_then(Value::as_bool).unwrap_or(false);
                    let volume = volume_percent(entry.get("volume"));
                    sinks.push(Sink {
                        id,
                        name,
                        title,
                        state,
                        mute,
                        volume,
                        tool: "pactl".to_string(),
                    });
                }
            }
        }
    }
    if sinks.is_empty() {
        // fallback to short list
        let out2 = run_cmd("pactl", &["list", "short", "sinks"])?;
        if !out2.status.success() {
            return None;
        }
        let txt = String::from_utf8_lossy(&out2.stdout);
        for line in txt.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 2 {
                sinks.push(Sink {
                    id: parts[0].to_string(),
                    name: parts[1].to_string(),
                    title: parts[1].to_string(),
                    state: parts.get(4).unwrap_or(&"").to_lowercase(),
                    mute: false,
                    volume: "?".to_string(),
                    tool: "pactl".to_string(),
                });
            }
        }
        if sinks.is_empty() {
            return None;
        }
    }
    let def = run_cmd("pactl", &["get-default-sink"])
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();
    Some((sinks, def))
}

fn volume_percent(vol: Option<&Value>) -> String {
    let Some(v) = vol else {
        return "?".to_string();
    };
    let Some(obj) = v.as_object() else {
        return "?".to_string();
    };
    for (_k, ch) in obj {
        if let Some(p) = ch.get("value_percent").and_then(Value::as_str) {
            return p.to_string();
        }
    }
    "?".to_string()
}

fn list_sinks_wpctl() -> Option<(Vec<Sink>, String)> {
    let out = run_cmd("wpctl", &["status"])?;
    if !out.status.success() {
        return None;
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut sinks = Vec::new();
    let mut in_sinks = false;
    let mut default_id = String::new();
    for line in txt.lines() {
        if line.contains("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks
            && (line.trim_start().starts_with("├") || line.trim_start().starts_with("└"))
            && !line.contains('.')
        {
            // section end heuristic; but be lenient
        }
        if !in_sinks {
            continue;
        }
        // look for lines like "│  *   62. Built-in Audio Analog Stereo [vol: 0.40]"
        let trimmed = line
            .trim()
            .trim_start_matches('│')
            .trim_start_matches('|')
            .trim();
        if trimmed.is_empty() {
            continue;
        }
        // end of sinks section when we hit Sources/Filters etc.
        if trimmed.starts_with("Sources:")
            || trimmed.starts_with("Filters:")
            || trimmed.starts_with("Streams:")
        {
            break;
        }
        let is_default = trimmed.starts_with('*');
        let t2 = trimmed.trim_start_matches('*').trim();
        // parse "62. Name [vol: 0.40]"
        let Some(dot) = t2.find('.') else {
            continue;
        };
        let id = t2[..dot].trim().to_string();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let rest = t2[dot + 1..].trim();
        let (title, vol) = if let Some(pos) = rest.find("[vol:") {
            let title = rest[..pos].trim().trim_end_matches([' ', '.']).to_string();
            let vpart = &rest[pos + 5..];
            let vend = vpart.find(']').unwrap_or(vpart.len());
            let raw = vpart[..vend].trim();
            let pct = raw
                .parse::<f64>()
                .ok()
                .map(|f| format!("{}%", (f * 100.0).round() as i64))
                .unwrap_or_else(|| raw.to_string());
            (
                if title.is_empty() {
                    rest.to_string()
                } else {
                    title
                },
                pct,
            )
        } else {
            (rest.to_string(), "?".to_string())
        };
        if is_default {
            default_id = id.clone();
        }
        sinks.push(Sink {
            name: title.clone(),
            title,
            id: id.clone(),
            state: if is_default {
                "running".to_string()
            } else {
                String::new()
            },
            mute: false,
            volume: vol,
            tool: "wpctl".to_string(),
        });
    }
    if sinks.is_empty() {
        return None;
    }
    Some((sinks, default_id))
}

fn activate_sink(payload: &Value, secondary: bool) -> bool {
    let tool = payload.get("tool").and_then(Value::as_str).unwrap_or("");
    let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
    let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
    let ok = match tool {
        "pactl" => {
            if name.is_empty() {
                return false;
            }
            let ok = run_cmd("pactl", &["set-default-sink", name])
                .map(|o| o.status.success())
                .unwrap_or(false);
            if !ok {
                return false;
            }
            if !secondary {
                // move playing streams
                if let Some(out) = run_cmd("pactl", &["list", "short", "sink-inputs"]) {
                    if out.status.success() {
                        let txt = String::from_utf8_lossy(&out.stdout);
                        for line in txt.lines() {
                            let input_id = line.split('\t').next().unwrap_or("").trim();
                            if !input_id.is_empty() && input_id.chars().all(|c| c.is_ascii_digit())
                            {
                                let _ = run_cmd("pactl", &["move-sink-input", input_id, name]);
                            }
                        }
                    }
                }
            }
            true
        }
        "wpctl" => {
            if id.is_empty() {
                return false;
            }
            run_cmd("wpctl", &["set-default", id])
                .map(|o| o.status.success())
                .unwrap_or(false)
        }
        _ => false,
    };
    if ok {
        show_kde_osd(name, id);
    }
    ok
}

fn show_kde_osd(name: &str, id: &str) {
    // Lightweight best-effort KDE Plasma OSD; silent fallback when unavailable.
    let label = if !name.is_empty() { name } else { id };
    let msg = format!("Output: {label}");
    for bin in ["qdbus6", "qdbus"] {
        let child = Command::new(bin)
            .args([
                "org.kde.plasmashell",
                "/org/kde/osdService",
                "org.kde.osdService",
                "showText",
                "audio-volume-high",
                &msg,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut c) = child {
            // Non-blocking: reap in background thread.
            std::thread::spawn(move || {
                let _ = c.wait();
            });
            return;
        }
    }
}

fn toggle_mute(payload: &Value) -> bool {
    let tool = payload.get("tool").and_then(Value::as_str).unwrap_or("");
    match tool {
        "pactl" => {
            let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() {
                return false;
            }
            run_cmd("pactl", &["set-sink-mute", name, "toggle"])
                .map(|o| o.status.success())
                .unwrap_or(false)
        }
        "wpctl" => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() {
                return false;
            }
            run_cmd("wpctl", &["set-mute", id, "toggle"])
                .map(|o| o.status.success())
                .unwrap_or(false)
        }
        _ => false,
    }
}
