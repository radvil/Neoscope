use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use neoscope_core::config::{load_user_map, save_user_map};
use neoscope_core::ipc;
use neoscope_core::paths::{config_path, socket_path};
use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Map, Value};

const CONFIRM_TTL_SECS: u64 = 10;

#[derive(Clone)]
struct CmdDef {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    dangerous: bool,
    argv: Option<&'static [&'static str]>,
    icon: &'static str,
}

fn defaults() -> Vec<CmdDef> {
    vec![
        CmdDef {
            id: "reboot",
            title: "Reboot",
            description: "Restart the system",
            dangerous: true,
            argv: Some(&["systemctl", "reboot"]),
            icon: "system-reboot",
        },
        CmdDef {
            id: "poweroff",
            title: "Power Off",
            description: "Shut down the system",
            dangerous: true,
            argv: Some(&["systemctl", "poweroff"]),
            icon: "system-shutdown",
        },
        CmdDef {
            id: "lockscreen",
            title: "Lock Screen",
            description: "Lock the current session",
            dangerous: true,
            argv: Some(&["loginctl", "lock-session"]),
            icon: "system-lock-screen",
        },
        CmdDef {
            id: "clear-cache",
            title: "Clear Cache",
            description: "Clear plugin caches and rebuild app index",
            dangerous: false,
            argv: None,
            icon: "edit-clear-history",
        },
        CmdDef {
            id: "switch-dark-mode",
            title: "Switch to Dark Mode",
            description: "Apply kapture default-dark preset (+ lovi-sophia theme when not following system)",
            dangerous: false,
            argv: Some(&[
                "kapture",
                "apply",
                "default-dark",
                "--theme=light",
                "--no-overlay",
                "--skip=wallpaper,window-rules,panel-layout",
                "--yes",
            ]),
            icon: "weather-clear-night",
        },
        CmdDef {
            id: "switch-light-mode",
            title: "Switch to Light Mode",
            description: "Apply kapture default-light preset (+ lovi-patricia theme when not following system)",
            dangerous: false,
            argv: Some(&[
                "kapture",
                "apply",
                "default-light",
                "--theme=dark",
                "--no-overlay",
                "--skip=wallpaper,window-rules,panel-layout",
                "--yes",
            ]),
            icon: "weather-clear",
        },
    ]
}

fn main() {
    run_plugin(handle);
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
            let status = run_payload(&payload);
            // Mouse-click activate: return ok so GUI hides; arm state persists in file.
            Response::ok(req.id, json!({"ok": status != "refused", "status": status}))
        }
        "action" => {
            let action = req
                .params
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            if action != "confirm" {
                return Response::ok(req.id, json!({"handled": false}));
            }
            let status = run_payload(&payload);
            if status == "executed" {
                // Best-effort: hide overlay after execution (matches python behavior).
                let _ = ipc::send_request(&socket_path(), &json!({"cmd":"hide"}));
            }
            Response::ok(req.id, json!({"handled": true, "status": status}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn trigger_filter(query: &str) -> Option<String> {
    let q = query.trim();
    let lowered = q.to_lowercase();
    if lowered == "/cmd" {
        return Some(String::new());
    }
    let prefix = "/cmd ";
    if lowered.starts_with(prefix) {
        return Some(q[prefix.len()..].trim().to_lowercase());
    }
    None
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn arm_file() -> PathBuf {
    std::env::temp_dir().join("neoscope-commandline-arm.json")
}

fn load_arms() -> Map<String, Value> {
    let path = arm_file();
    let Ok(text) = std::fs::read_to_string(path) else {
        return Map::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return Map::new();
    };
    let now = now_secs();
    map.into_iter()
        .filter(|(_k, v)| v.get("expires").and_then(Value::as_u64).unwrap_or(0) > now)
        .collect()
}

fn save_arms(map: &Map<String, Value>) {
    let path = arm_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body =
        serde_json::to_string(&Value::Object(map.clone())).unwrap_or_else(|_| "{}".to_string());
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn prune_arms() -> Map<String, Value> {
    let map = load_arms();
    if !map.is_empty() {
        save_arms(&map);
    }
    map
}

fn qualified(plugin: &str, id: &str) -> String {
    if plugin.is_empty() {
        id.to_string()
    } else {
        format!("{plugin}:{id}")
    }
}

fn search(query: &str) -> Vec<Value> {
    let Some(needle) = trigger_filter(query) else {
        return vec![];
    };
    let arms = prune_arms();
    let defs = defaults();

    // While armed, show only confirm row.
    for def in &defs {
        let qid = qualified("commandline", def.id);
        if let Some(arm) = arms.get(&qid) {
            let nonce = arm.get("nonce").and_then(Value::as_str).unwrap_or("");
            return vec![json!({
                "kind": "command",
                "plugin": "commandline",
                "provider": "commandline",
                "title": format!("Confirm: {}?", def.title),
                "subtitle": format!("Press Enter again to execute · {}", def.description),
                "icon": def.icon,
                "searchBarIcon": "commandline.svg",
                "uiSlot": "",
                "badges": ["⚠ Danger"],
                "ui": {"row": {"badgeTone": "warning"}},
                "payload": {
                    "command_id": qid,
                    "id": def.id,
                    "plugin": "commandline",
                    "dangerous": true,
                    "confirm": true,
                    "nonce": nonce
                },
                "actions": []
            })];
        }
    }

    let mut out = Vec::new();
    for def in &defs {
        let qid = qualified("commandline", def.id);
        let hay =
            format!("{} {} {} commandline", def.id, def.title, def.description).to_lowercase();
        if !needle.is_empty() && !needle.split_whitespace().all(|w| hay.contains(w)) {
            continue;
        }
        let hint = if def.dangerous {
            "Enter: confirm needed"
        } else {
            "Enter: run"
        };
        let mut item = json!({
            "kind": "command",
            "plugin": "commandline",
            "provider": "commandline",
            "title": def.title,
            "subtitle": format!("Command · {hint}"),
            "icon": def.icon,
            "searchBarIcon": "commandline.svg",
            "uiSlot": "",
            "payload": {
                "command_id": qid,
                "id": def.id,
                "plugin": "commandline",
                "dangerous": def.dangerous,
                "confirm": false
            },
            "actions": []
        });
        if def.dangerous {
            item["badges"] = json!(["⚠ Danger"]);
            item["ui"] = json!({"row": {"badgeTone": "warning"}});
        }
        out.push(item);
    }
    out
}

fn run_payload(payload: &Value) -> String {
    let command_id = payload
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let plugin_id = payload
        .get("plugin")
        .and_then(Value::as_str)
        .unwrap_or("commandline")
        .to_string();
    let qid = payload
        .get("command_id")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .unwrap_or_else(|| qualified(&plugin_id, &command_id));
    if command_id.is_empty() {
        return "refused".to_string();
    }

    let defs = defaults();
    let Some(def) = defs
        .into_iter()
        .find(|d| d.id == command_id && plugin_id == "commandline")
    else {
        // No foreign command execution in this minimal port.
        return "refused".to_string();
    };

    if def.dangerous {
        let mut arms = prune_arms();
        let is_confirm = payload
            .get("confirm")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let nonce = payload
            .get("nonce")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !is_confirm {
            // Arm.
            let new_nonce = format!("{}-{}", now_secs(), std::process::id());
            arms.insert(
                qid.clone(),
                json!({"expires": now_secs() + CONFIRM_TTL_SECS, "nonce": new_nonce}),
            );
            save_arms(&arms);
            return "armed".to_string();
        }
        // Confirm: require live arm and matching nonce.
        let Some(arm) = arms.get(&qid) else {
            return "refused".to_string();
        };
        let expected = arm.get("nonce").and_then(Value::as_str).unwrap_or("");
        if nonce.is_empty() || nonce != expected {
            return "refused".to_string();
        }
        arms.remove(&qid);
        if arms.is_empty() {
            let _ = std::fs::remove_file(arm_file());
        } else {
            save_arms(&arms);
        }
    }

    // Execute allowlisted own command.
    let ok = execute_default(def.id, def.argv);
    if ok {
        "executed".to_string()
    } else {
        "refused".to_string()
    }
}

fn execute_default(id: &str, argv: Option<&'static [&'static str]>) -> bool {
    match id {
        "clear-cache" => {
            // Prefer daemon IPC (clears plugin caches + rebuilds app index).
            let resp = ipc::send_request(&socket_path(), &json!({"cmd":"clear_cache"}));
            match resp {
                Ok(v) => v.get("ok").and_then(Value::as_bool).unwrap_or(false),
                Err(_) => false,
            }
        }
        "switch-dark-mode" | "switch-light-mode" => {
            let ok = run_argv(argv);
            if ok {
                let cfg = load_user_map(&config_path()).unwrap_or_default();
                let follow_system = cfg
                    .get("followSystem")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if !follow_system {
                    let theme = if id == "switch-dark-mode" {
                        "lovi-sophia"
                    } else {
                        "lovi-patricia"
                    };
                    let _ = apply_theme_name(theme);
                }
            }
            ok
        }
        _ => run_argv(argv),
    }
}

fn run_argv(argv: Option<&'static [&'static str]>) -> bool {
    let Some(argv) = argv else {
        return false;
    };
    if argv.is_empty() {
        return false;
    }
    let bin = argv[0];
    let Some(path) = which(bin) else {
        return false;
    };
    Command::new(path)
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn which(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn apply_theme_name(name: &str) -> Result<(), String> {
    let path = config_path();
    let mut map = load_user_map(&path)?;
    map.insert("followSystem".to_string(), Value::Bool(false));
    map.insert(
        "activeColorscheme".to_string(),
        Value::String(name.to_string()),
    );
    save_user_map(&path, &map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_queries_without_cmd_prefix() {
        assert!(search("").is_empty());
        assert!(search("reboot").is_empty());
        assert!(search("/other").is_empty());
    }

    #[test]
    fn search_lists_commands_with_cmd_prefix() {
        let items = search("/cmd");
        let ids: Vec<&str> = items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "reboot",
                "poweroff",
                "lockscreen",
                "clear-cache",
                "switch-dark-mode",
                "switch-light-mode",
            ]
        );
    }

    #[test]
    fn search_filters_commands_by_query() {
        let cache_items = search("/cmd cache");
        let cache_ids: Vec<&str> = cache_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(cache_ids, vec!["clear-cache"]);

        let dark_items = search("/cmd dark");
        let dark_ids: Vec<&str> = dark_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(dark_ids, vec!["switch-dark-mode"]);
    }
}
