use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, ActivateReply, Effect, Request, Response};
use serde_json::{json, Value};

fn user_config_dir() -> std::path::PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_CONFIG_DIR") {
        if !path.is_empty() {
            return std::path::PathBuf::from(path);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return std::path::PathBuf::from(xdg).join("neoscope");
    }
    match std::env::var_os("HOME") {
        Some(home) => std::path::PathBuf::from(home).join(".config/neoscope"),
        None => std::path::PathBuf::from(".config/neoscope"),
    }
}

fn read_follow_system() -> bool {
    let path = user_config_dir().join("config.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return true;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return true;
    };
    map.get("followSystem")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

#[derive(Clone, Debug, PartialEq)]
struct CmdDef {
    id: String,
    title: String,
    description: String,
    dangerous: bool,
    argv: Vec<String>,
    effects: Vec<Effect>,
    icon: String,
}

trait CommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String>;
}

struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String> {
        let Some(bin) = argv.first() else {
            return Err("empty argv".to_string());
        };
        let mut child = Command::new(bin)
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn '{bin}': {e}"))?;
        // Reap in the background so `activate` returns immediately (<3s timeout).
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

struct State {
    commands: Vec<CmdDef>,
    follow_system: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            commands: default_commands(),
            follow_system: read_follow_system(),
        }
    }
}

fn default_commands() -> Vec<CmdDef> {
    let raw: Value =
        serde_json::from_str(include_str!("../../../../extras/commandline/plugin.json"))
            .unwrap_or_else(|_| json!({}));
    raw.get("options")
        .and_then(|o| o.get("commands"))
        .and_then(Value::as_array)
        .map(|arr| parse_command_list(arr))
        .unwrap_or_default()
}

fn parse_command_entry(val: &Value) -> Option<CmdDef> {
    let id = val.get("id").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }
    let title = val
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_string();
    let description = val
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let dangerous = val
        .get("dangerous")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let icon = val
        .get("icon")
        .and_then(Value::as_str)
        .unwrap_or("utilities-terminal")
        .to_string();
    let argv: Vec<String> = val
        .get("argv")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let effects: Vec<Effect> = val
        .get("effects")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    Some(CmdDef {
        id: id.to_string(),
        title,
        description,
        dangerous,
        argv,
        effects,
        icon,
    })
}

fn parse_command_list(arr: &[Value]) -> Vec<CmdDef> {
    arr.iter().filter_map(parse_command_entry).collect()
}

fn merge_commands(manifest_options: Option<&Value>, user_config: Option<&Value>) -> Vec<CmdDef> {
    let mut base = manifest_options
        .and_then(|o| o.get("commands"))
        .and_then(Value::as_array)
        .map(|arr| parse_command_list(arr))
        .unwrap_or_else(default_commands);

    if let Some(cfg_cmds) = user_config
        .and_then(|c| c.get("commands"))
        .and_then(Value::as_array)
    {
        for cmd in parse_command_list(cfg_cmds) {
            if let Some(existing) = base.iter_mut().find(|c| c.id == cmd.id) {
                *existing = cmd;
            } else {
                base.push(cmd);
            }
        }
    }
    base
}

fn main() {
    let mut state = State::default();
    let runner = SystemCommandRunner;
    run_plugin(|req| handle(req, &mut state, &runner));
}

fn handle(req: &Request, state: &mut State, runner: &dyn CommandRunner) -> Response {
    match req.method.as_str() {
        "init" => {
            let opts = req.params.get("options");
            let cfg = req.params.get("config");
            if opts.is_some() || cfg.is_some() {
                state.commands = merge_commands(opts, cfg);
            }
            state.follow_system = read_follow_system();
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            let opts = req.params.get("options");
            let cfg = req.params.get("config");
            if opts.is_some() || cfg.is_some() {
                state.commands = merge_commands(opts, cfg);
            }
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(req.id, json!({"items": search(query, &state.commands)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            state.follow_system = read_follow_system();
            Response::ok(
                req.id,
                activate(&payload, &state.commands, runner, state.follow_system),
            )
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

fn search(query: &str, commands: &[CmdDef]) -> Vec<Value> {
    let Some(needle) = trigger_filter(query) else {
        return vec![];
    };

    let mut out = Vec::new();
    for def in commands {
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
            "kind": "plugin",
            "plugin": "commandline",
            "provider": "commandline",
            "title": def.title,
            "subtitle": format!("Command · {hint}"),
            "icon": def.icon,
            "searchBarIcon": "commandline.svg",
            "uiSlot": "",
            "payload": {
                "id": def.id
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

fn activate(
    payload: &Value,
    commands: &[CmdDef],
    runner: &dyn CommandRunner,
    follow_system: bool,
) -> Value {
    let command_id = payload
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if command_id.is_empty() {
        return json!({"ok": false, "error": "missing command id"});
    }

    let Some(def) = commands.iter().find(|d| d.id == command_id) else {
        return json!({"ok": false, "error": format!("unknown command: {command_id}")});
    };

    if def.dangerous {
        let confirmed = payload
            .get("confirmed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !confirmed {
            return ActivateReply::confirm(
                format!("Press Enter again to execute · {}", def.description),
                json!({"id": def.id, "confirmed": true}),
            )
            .into_value();
        }
    }

    if !def.argv.is_empty() {
        if let Err(err) = runner.run(&def.argv) {
            return json!({"ok": false, "error": err});
        }
    }

    let effects: Vec<Effect> = if follow_system {
        def.effects
            .iter()
            .filter(|e| {
                !matches!(
                    e,
                    Effect::SetTheme {
                        follow_system: None | Some(false),
                        ..
                    }
                )
            })
            .cloned()
            .collect()
    } else {
        def.effects.clone()
    };

    if !effects.is_empty() {
        return ActivateReply::effects(effects).into_value();
    }

    json!({"ok": true})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingCommandRunner {
        recorded: Mutex<Vec<Vec<String>>>,
    }

    impl RecordingCommandRunner {
        fn recorded(&self) -> Vec<Vec<String>> {
            self.recorded.lock().unwrap().clone()
        }
    }

    impl CommandRunner for RecordingCommandRunner {
        fn run(&self, argv: &[String]) -> Result<(), String> {
            self.recorded.lock().unwrap().push(argv.to_vec());
            Ok(())
        }
    }

    #[test]
    fn search_ignores_queries_without_cmd_prefix() {
        let cmds = default_commands();
        assert!(search("", &cmds).is_empty());
        assert!(search("reboot", &cmds).is_empty());
        assert!(search("/other", &cmds).is_empty());
    }

    #[test]
    fn search_lists_commands_with_cmd_prefix_as_plugin_rows() {
        let cmds = default_commands();
        let items = search("/cmd", &cmds);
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
        assert!(items
            .iter()
            .all(|i| i.get("kind") == Some(&json!("plugin"))));
    }

    #[test]
    fn search_filters_commands_by_query() {
        let cmds = default_commands();
        let cache_items = search("/cmd cache", &cmds);
        let cache_ids: Vec<&str> = cache_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(cache_ids, vec!["clear-cache"]);

        let dark_items = search("/cmd dark", &cmds);
        let dark_ids: Vec<&str> = dark_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(dark_ids, vec!["switch-dark-mode"]);
    }

    #[test]
    fn user_config_overrides_and_adds_commands_without_rebuild() {
        let mut state = State::default();
        let runner = RecordingCommandRunner::default();
        let req = Request {
            id: 1,
            method: "init".to_string(),
            params: json!({
                "options": {
                    "commands": [
                        {"id": "hello", "title": "Hello", "argv": ["echo", "hi"]}
                    ]
                },
                "config": {
                    "commands": [
                        {"id": "hello", "title": "Hello Override", "argv": ["echo", "override"]},
                        {"id": "custom", "title": "Custom Cmd", "argv": ["echo", "custom"]}
                    ]
                }
            }),
        };
        let resp = handle(&req, &mut state, &runner);
        assert_eq!(resp.result, Some(json!({"ready": true})));

        let items = search("/cmd", &state.commands);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].get("title"), Some(&json!("Hello Override")));
        assert_eq!(items[1].get("title"), Some(&json!("Custom Cmd")));

        let act = activate(&json!({"id": "custom"}), &state.commands, &runner, false);
        assert_eq!(act, json!({"ok": true}));
        assert_eq!(
            runner.recorded(),
            vec![vec!["echo".to_string(), "custom".to_string()]]
        );
    }

    #[test]
    fn dangerous_command_returns_confirm_then_records_on_second_press() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        // First press returns confirm prompt and runs nothing.
        let first = activate(&json!({"id": "reboot"}), &cmds, &runner, false);
        assert!(runner.recorded().is_empty());
        let confirm = first.get("confirm").expect("expected confirm reply");
        assert!(confirm
            .get("message")
            .and_then(Value::as_str)
            .unwrap()
            .contains("Press Enter again"));
        let next_payload = confirm.get("payload").cloned().unwrap();

        // Second press with confirmed payload records argv without spawning.
        let second = activate(&next_payload, &cmds, &runner, false);
        assert_eq!(second, json!({"ok": true}));
        assert_eq!(
            runner.recorded(),
            vec![vec!["systemctl".to_string(), "reboot".to_string()]]
        );
    }

    #[test]
    fn clear_cache_and_theme_commands_return_protocol_effects() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        let clear = activate(&json!({"id": "clear-cache"}), &cmds, &runner, false);
        assert_eq!(clear, json!({"effects": [{"type": "clear_cache"}]}));
        assert!(runner.recorded().is_empty());

        let dark = activate(&json!({"id": "switch-dark-mode"}), &cmds, &runner, false);
        assert_eq!(
            dark,
            json!({"effects": [{"type": "set_theme", "name": "lovi-sophia"}]})
        );
        assert_eq!(runner.recorded().len(), 1);
        assert_eq!(runner.recorded()[0][0], "kapture");
    }

    #[test]
    fn switch_mode_skips_pinned_theme_when_follow_system_enabled() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        let dark = activate(&json!({"id": "switch-dark-mode"}), &cmds, &runner, true);
        // followSystem is on: do not pin a named theme, but still run the kapture argv.
        assert_eq!(dark, json!({"ok": true}));
        assert_eq!(runner.recorded().len(), 1);
        assert_eq!(
            runner.recorded()[0],
            vec![
                "kapture",
                "apply",
                "default-dark",
                "--theme=light",
                "--no-overlay",
                "--skip=wallpaper,window-rules,panel-layout",
                "--yes",
            ]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
        );

        let light = activate(&json!({"id": "switch-light-mode"}), &cmds, &runner, true);
        assert_eq!(light, json!({"ok": true}));
        assert_eq!(runner.recorded().len(), 2);
        assert_eq!(runner.recorded()[1][0], "kapture");
    }
}
