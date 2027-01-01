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

fn read_colorscheme() -> String {
    let path = user_config_dir().join("config.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return "auto".to_string();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return "auto".to_string();
    };
    map.get("colorscheme")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("auto")
        .to_string()
}

fn read_auto_colorscheme() -> bool {
    read_colorscheme().eq_ignore_ascii_case("auto")
}

fn kdeglobals_window_bg_is_dark(text: &str) -> Option<bool> {
    let mut in_window = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_window = line.eq_ignore_ascii_case("[Colors:Window]");
            continue;
        }
        if !in_window {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("BackgroundNormal") {
                let nums: Vec<f64> = val
                    .split(',')
                    .filter_map(|s| s.trim().parse::<f64>().ok())
                    .collect();
                if nums.len() >= 3 {
                    let lum = 0.2126 * nums[0] + 0.7152 * nums[1] + 0.0722 * nums[2];
                    return Some(lum < 128.0);
                }
            }
        }
    }
    None
}

fn detect_currently_dark() -> bool {
    let scheme = read_colorscheme().to_lowercase();
    match scheme.as_str() {
        "lovi-patricia" | "lovi-adelina" => return false,
        "lovi-sophia" | "tokyonight" | "catppuccin" => return true,
        _ => {}
    }
    let kde_path = if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty())
    {
        std::path::PathBuf::from(xdg).join("kdeglobals")
    } else if let Some(home) = std::env::var_os("HOME") {
        std::path::PathBuf::from(home).join(".config/kdeglobals")
    } else {
        std::path::PathBuf::from(".config/kdeglobals")
    };
    if let Ok(text) = std::fs::read_to_string(kde_path) {
        if let Some(dark) = kdeglobals_window_bg_is_dark(&text) {
            return dark;
        }
    }
    false
}

fn toggle_dark_light_plan(currently_dark: bool) -> (Vec<String>, Vec<Effect>) {
    let (preset, theme_flag, scheme) = if currently_dark {
        ("default-light", "--theme=dark", "lovi-patricia")
    } else {
        ("default-dark", "--theme=light", "lovi-sophia")
    };
    let argv = vec![
        "kapture".to_string(),
        "apply".to_string(),
        preset.to_string(),
        theme_flag.to_string(),
        "--no-overlay".to_string(),
        "--skip=wallpaper,window-rules,panel-layout".to_string(),
        "--yes".to_string(),
    ];
    let effects = vec![Effect::set_theme(scheme)];
    (argv, effects)
}

#[derive(Clone, Debug, PartialEq)]
struct CmdDef {
    id: String,
    title: String,
    description: String,
    dangerous: bool,
    badge: Option<String>,
    argv: Vec<String>,
    effects: Vec<Effect>,
    icon: String,
}

trait CommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String>;

    /// Run `argv` and return trimmed stdout (for state-reading calls
    /// such as KWin NightLight `inhibit`, which returns a cookie).
    fn capture(&self, argv: &[String]) -> Result<String, String> {
        let bin = argv.first().ok_or_else(|| "empty argv".to_string())?;
        let out = Command::new(bin)
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("failed to run '{bin}': {e}"))?;
        if !out.status.success() {
            return Err(format!("'{bin}' failed ({})", out.status));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String> {
        let Some(bin) = argv.first() else {
            return Err("empty argv".to_string());
        };
        let wait_briefly = bin == "kapture";
        let mut cmd = Command::new(bin);
        cmd.args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(if wait_briefly {
                Stdio::piped()
            } else {
                Stdio::null()
            });
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn '{bin}': {e}"))?;

        if wait_briefly {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let stderr_text = read_stderr(child.stderr.take());
                        if !status.success() {
                            if stderr_text.is_empty() {
                                eprintln!("commandline: '{bin}' failed with {status}");
                                return Err(format!("'{bin}' failed ({status})"));
                            }
                            eprintln!("commandline: '{bin}' failed with {status}: {stderr_text}");
                            return Err(format!("'{bin}' failed ({status}): {stderr_text}"));
                        }
                        return Ok(());
                    }
                    Ok(None) => {
                        if std::time::Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                    Err(e) => {
                        eprintln!("commandline: failed to wait on '{bin}': {e}");
                        break;
                    }
                }
            }
            let bin_name = bin.clone();
            std::thread::spawn(move || {
                let stderr = child.stderr.take();
                if let Ok(status) = child.wait() {
                    if !status.success() {
                        let stderr_text = read_stderr(stderr);
                        if stderr_text.is_empty() {
                            eprintln!("commandline: '{bin_name}' failed with {status}");
                        } else {
                            eprintln!(
                                "commandline: '{bin_name}' failed with {status}: {stderr_text}"
                            );
                        }
                    }
                }
            });
            return Ok(());
        }

        // Reap in the background so `activate` returns immediately (<3s timeout).
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

fn read_stderr(stderr: Option<std::process::ChildStderr>) -> String {
    use std::io::Read as _;
    let Some(mut err) = stderr else {
        return String::new();
    };
    let mut buf = String::new();
    let _ = err.read_to_string(&mut buf);
    buf.trim().to_string()
}

struct State {
    command_remainder: Option<String>,
    plugin_dir: Option<std::path::PathBuf>,
    commands: Vec<CmdDef>,
    prefixes: Vec<String>,
    auto_colorscheme: bool,
    /// Cookie from KWin NightLight `inhibit()` while *this plugin*
    /// holds the inhibit; `None` when it does not. The plugin process
    /// is long-lived, so the cookie survives between activations.
    night_light_cookie: Option<u32>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            plugin_dir: None,
            commands: default_commands(),
            prefixes: Vec::new(),
            command_remainder: None,
            auto_colorscheme: read_auto_colorscheme(),
            night_light_cookie: None,
        }
    }
}

fn load_base_commands(plugin_dir: Option<&std::path::Path>) -> Vec<CmdDef> {
    if let Some(dir) = plugin_dir {
        let manifest_path = dir.join("plugin.json");
        if let Ok(text) = std::fs::read_to_string(manifest_path) {
            if let Ok(raw) = serde_json::from_str::<Value>(&text) {
                if let Some(arr) = raw
                    .get("options")
                    .and_then(|o| o.get("commands"))
                    .and_then(Value::as_array)
                {
                    return parse_command_list(arr);
                }
            }
        }
    }
    default_commands()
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
    let badge = val
        .get("badge")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());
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
        badge,
        argv,
        effects,
        icon,
    })
}

fn parse_command_list(arr: &[Value]) -> Vec<CmdDef> {
    arr.iter().filter_map(parse_command_entry).collect()
}

fn apply_command_patch(existing: &mut CmdDef, patch: &Value) {
    if let Some(title) = patch
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        existing.title = title.to_string();
    }
    if let Some(description) = patch.get("description").and_then(Value::as_str) {
        existing.description = description.to_string();
    }
    if let Some(icon) = patch
        .get("icon")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        existing.icon = icon.to_string();
    }
    let argv_overridden = if let Some(arr) = patch.get("argv").and_then(Value::as_array) {
        existing.argv = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        true
    } else {
        false
    };
    if let Some(effects_val) = patch.get("effects") {
        if let Ok(effects) = serde_json::from_value::<Vec<Effect>>(effects_val.clone()) {
            existing.effects = effects;
        }
    }
    if let Some(badge) = patch
        .get("badge")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        existing.badge = Some(badge.to_ascii_uppercase());
    }
    if let Some(dangerous) = patch.get("dangerous").and_then(Value::as_bool) {
        existing.dangerous = dangerous;
    } else if argv_overridden {
        // Require confirmation when a user replaces `argv` without explicitly setting `dangerous`.
        existing.dangerous = true;
    }
}

fn merge_commands(
    plugin_dir: Option<&std::path::Path>,
    user_config: Option<&Value>,
) -> Vec<CmdDef> {
    let mut base = load_base_commands(plugin_dir);

    if let Some(cfg_cmds) = user_config
        .and_then(|c| c.get("commands"))
        .and_then(Value::as_array)
    {
        for entry in cfg_cmds {
            let Some(id) = entry
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if let Some(existing) = base.iter_mut().find(|c| c.id == id) {
                apply_command_patch(existing, entry);
            } else if let Some(cmd) = parse_command_entry(entry) {
                base.push(cmd);
            }
        }
    }
    base
}

fn refresh_commands(state: &mut State, user_config: Option<&Value>) {
    state.commands = merge_commands(state.plugin_dir.as_deref(), user_config);
}

fn main() {
    let mut state = State::default();
    let runner = SystemCommandRunner;
    run_plugin(|req| handle(req, &mut state, &runner));
}

fn handle(req: &Request, state: &mut State, runner: &dyn CommandRunner) -> Response {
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
            if let Some(dir) = req
                .params
                .get("pluginDir")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                state.plugin_dir = Some(std::path::PathBuf::from(dir));
            }
            refresh_commands(state, req.params.get("config"));
            state.auto_colorscheme = read_auto_colorscheme();
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            refresh_commands(state, req.params.get("config"));
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(
                req.id,
                json!({"items": search(query, &state.commands, &state.prefixes, state.command_remainder.as_deref())}),
            )
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            state.auto_colorscheme = read_auto_colorscheme();
            // toggle-night-light is stateful (needs the inhibit cookie
            // from the previous activation), unlike static argv presets —
            // same precedent as toggle-dark-mode being special-cased.
            let night_id = payload.get("id").and_then(Value::as_str).unwrap_or("");
            let night_def = if night_id == "toggle-night-light" {
                state.commands.iter().find(|d| d.id == night_id)
            } else {
                None
            };
            if let Some(def) = night_def.filter(|d| !d.dangerous) {
                let _ = def;
                let result = match toggle_night_light(&mut state.night_light_cookie, runner) {
                    Ok(mode) => json!({"ok": true, "nightLight": mode}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
                return Response::ok(req.id, result);
            }
            Response::ok(
                req.id,
                activate(&payload, &state.commands, runner, state.auto_colorscheme),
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

const NIGHT_LIGHT_CALL: &[&str] = &[
    "busctl",
    "--user",
    "call",
    "org.kde.KWin.NightLight",
    "/org/kde/KWin/NightLight",
    "org.kde.KWin.NightLight",
];

fn parse_cookie(stdout: &str) -> Option<u32> {
    // busctl prints e.g. "u 7"; take the last whitespace token.
    stdout.split_whitespace().next_back()?.parse::<u32>().ok()
}

/// Toggle *our* KWin NightLight inhibit: if this plugin holds a cookie,
/// release it; otherwise inhibit and remember the returned cookie.
/// Returns "inhibited"/"uninhibited" for the result payload. Errors
/// (no busctl, no NightLight interface) propagate to the caller.
fn toggle_night_light(
    cookie: &mut Option<u32>,
    runner: &dyn CommandRunner,
) -> Result<String, String> {
    if let Some(c) = *cookie {
        let mut argv: Vec<String> = NIGHT_LIGHT_CALL.iter().map(|s| s.to_string()).collect();
        argv.push("uninhibit".to_string());
        argv.push("u".to_string());
        argv.push(c.to_string());
        runner.run(&argv)?;
        *cookie = None;
        Ok("uninhibited".to_string())
    } else {
        let mut argv: Vec<String> = NIGHT_LIGHT_CALL.iter().map(|s| s.to_string()).collect();
        argv.push("inhibit".to_string());
        let out = runner.capture(&argv)?;
        let c = parse_cookie(&out)
            .ok_or_else(|| format!("unexpected NightLight inhibit reply: {out:?}"))?;
        *cookie = Some(c);
        Ok("inhibited".to_string())
    }
}

fn trigger_filter(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(r) = remainder {
        return Some(r.to_lowercase());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes).map(|s| s.to_lowercase())
}

fn search(
    query: &str,
    commands: &[CmdDef],
    prefixes: &[String],
    remainder: Option<&str>,
) -> Vec<Value> {
    let Some(needle) = trigger_filter(query, prefixes, remainder) else {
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
            "searchBarIcon": "utilities-terminal",
            "uiSlot": "",
            "payload": {
                "id": def.id
            },
            "actions": []
        });
        let badge = def
            .badge
            .clone()
            .or_else(|| def.dangerous.then(|| "DANGER".to_string()));
        if let Some(badge) = badge {
            item["badges"] = json!([format!("⚠ {badge}")]);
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
    auto_colorscheme: bool,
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

    let (argv, base_effects) = if def.id == "toggle-dark-mode" {
        let dark = payload
            .get("currentlyDark")
            .and_then(Value::as_bool)
            .unwrap_or_else(detect_currently_dark);
        toggle_dark_light_plan(dark)
    } else {
        (def.argv.clone(), def.effects.clone())
    };

    if !argv.is_empty() {
        if let Err(err) = runner.run(&argv) {
            return json!({"ok": false, "error": err});
        }
    }

    let effects: Vec<Effect> = if auto_colorscheme {
        base_effects
            .iter()
            .filter(
                |e| !matches!(e, Effect::SetTheme { name } if !name.eq_ignore_ascii_case("auto")),
            )
            .cloned()
            .collect()
    } else {
        base_effects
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
        captured: Mutex<Vec<Vec<String>>>,
        capture_reply: Mutex<Option<Result<String, String>>>,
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

        fn capture(&self, argv: &[String]) -> Result<String, String> {
            self.captured.lock().unwrap().push(argv.to_vec());
            match &*self.capture_reply.lock().unwrap() {
                Some(r) => r.clone(),
                None => Ok("u 7".to_string()),
            }
        }
    }

    #[test]
    fn night_light_toggle_inhibits_then_uninhibits_with_cookie() {
        let runner = RecordingCommandRunner::default();
        let mut cookie = None;
        assert_eq!(
            toggle_night_light(&mut cookie, &runner).unwrap(),
            "inhibited"
        );
        assert_eq!(cookie, Some(7));
        assert_eq!(
            toggle_night_light(&mut cookie, &runner).unwrap(),
            "uninhibited"
        );
        assert_eq!(cookie, None);
        let captured = runner.captured.lock().unwrap().clone();
        assert!(captured[0].iter().any(|a| a == "inhibit"));
        let recorded = runner.recorded.lock().unwrap().clone();
        assert!(recorded[0].iter().any(|a| a == "uninhibit"));
        assert!(recorded[0].iter().any(|a| a == "7"));
    }

    #[test]
    fn night_light_toggle_propagates_errors_and_keeps_cookie_state() {
        let runner = RecordingCommandRunner::default();
        *runner.capture_reply.lock().unwrap() = Some(Err("busctl failed".to_string()));
        let mut cookie = None;
        assert!(toggle_night_light(&mut cookie, &runner).is_err());
        assert_eq!(cookie, None);
    }

    #[test]
    fn night_light_preset_is_registered() {
        let cmds = default_commands();
        assert!(cmds.iter().any(|d| d.id == "toggle-night-light"));
    }

    #[test]
    fn search_ignores_queries_without_cmd_prefix() {
        let cmds = default_commands();
        assert!(search("", &cmds, &["/cmd".to_string()], None).is_empty());
        assert!(search("reboot", &cmds, &["/cmd".to_string()], None).is_empty());
        assert!(search("/other", &cmds, &["/cmd".to_string()], None).is_empty());
    }

    #[test]
    fn search_lists_commands_with_cmd_prefix_as_plugin_rows() {
        let cmds = default_commands();
        let items = search("/cmd", &cmds, &["/cmd".to_string()], None);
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
                "toggle-dark-mode",
                "toggle-transparency",
                "toggle-night-light",
            ]
        );
        assert!(items
            .iter()
            .all(|i| i.get("kind") == Some(&json!("plugin"))));
    }

    #[test]
    fn search_filters_commands_by_query() {
        let cmds = default_commands();
        let cache_items = search("/cmd cache", &cmds, &["/cmd".to_string()], None);
        let cache_ids: Vec<&str> = cache_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(cache_ids, vec!["clear-cache"]);

        let dark_items = search("/cmd dark", &cmds, &["/cmd".to_string()], None);
        let dark_ids: Vec<&str> = dark_items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        assert_eq!(dark_ids, vec!["toggle-dark-mode"]);
    }

    #[test]
    fn user_config_overrides_and_adds_commands_without_rebuild() {
        let mut state = State::default();
        let runner = RecordingCommandRunner::default();
        let plugin_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extras/commandline");
        let req = Request {
            id: 1,
            method: "init".to_string(),
            params: json!({
                "pluginDir": plugin_dir.to_string_lossy(),
                // Simulate core's shallow merge replacing `options.commands`.
                "options": {
                    "commands": [
                        {"id": "custom", "title": "Custom Cmd", "argv": ["echo", "custom"]}
                    ]
                },
                "config": {
                    "commands": [
                        {"id": "lockscreen", "title": "Lock Now"},
                        {"id": "reboot", "argv": ["echo", "safe-reboot"]},
                        {"id": "custom", "title": "Custom Cmd", "argv": ["echo", "custom"]},
                        123,
                        {"title": "missing-id"}
                    ]
                }
            }),
        };
        let resp = handle(&req, &mut state, &runner);
        assert_eq!(resp.result, Some(json!({"ready": true})));

        let items = search("/cmd", &state.commands, &["/cmd".to_string()], None);
        let ids: Vec<&str> = items
            .iter()
            .filter_map(|item| item.get("payload")?.get("id")?.as_str())
            .collect();
        // All 8 defaults remain alongside the added command.
        assert_eq!(
            ids,
            vec![
                "reboot",
                "poweroff",
                "lockscreen",
                "clear-cache",
                "toggle-dark-mode",
                "toggle-transparency",
                "toggle-night-light",
                "custom",
            ]
        );

        // Retitling lockscreen preserves its dangerous flag and original argv.
        assert_eq!(items[2].get("title"), Some(&json!("Lock Now")));
        let lock_first = activate(
            &json!({"id": "lockscreen"}),
            &state.commands,
            &runner,
            false,
        );
        assert!(lock_first.get("confirm").is_some());
        assert!(runner.recorded().is_empty());

        // Overriding reboot argv without `dangerous` requires confirmation.
        let reboot_first = activate(&json!({"id": "reboot"}), &state.commands, &runner, false);
        assert!(reboot_first.get("confirm").is_some());
        assert!(runner.recorded().is_empty());

        let act = activate(&json!({"id": "custom"}), &state.commands, &runner, false);
        assert_eq!(act, json!({"ok": true}));
        assert_eq!(
            runner.recorded(),
            vec![vec!["echo".to_string(), "custom".to_string()]]
        );
    }

    #[test]
    fn overriding_argv_with_explicit_dangerous_false_skips_confirm() {
        let mut state = State::default();
        let runner = RecordingCommandRunner::default();
        let req = Request {
            id: 1,
            method: "search".to_string(),
            params: json!({
                "query": "/cmd",
                "config": {
                    "commands": [
                        {"id": "reboot", "argv": ["echo", "direct-reboot"], "dangerous": false}
                    ]
                }
            }),
        };
        let _ = handle(&req, &mut state, &runner);
        let act = activate(&json!({"id": "reboot"}), &state.commands, &runner, false);
        assert_eq!(act, json!({"ok": true}));
        assert_eq!(
            runner.recorded(),
            vec![vec!["echo".to_string(), "direct-reboot".to_string()]]
        );
    }

    #[test]
    fn dangerous_command_returns_confirm_then_records_on_second_press() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        // First press returns confirm prompt and runs nothing.
        let first = activate(&json!({"id": "lockscreen"}), &cmds, &runner, false);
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
            vec![vec!["loginctl".to_string(), "lock-session".to_string()]]
        );
    }

    #[test]
    fn reboot_and_poweroff_use_kde_logout_prompt_without_two_step_confirm() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        let reboot = activate(&json!({"id": "reboot"}), &cmds, &runner, false);
        assert_eq!(reboot, json!({"ok": true}));

        let poweroff = activate(&json!({"id": "poweroff"}), &cmds, &runner, false);
        assert_eq!(poweroff, json!({"ok": true}));

        assert_eq!(
            runner.recorded(),
            vec![
                vec![
                    "busctl",
                    "--user",
                    "call",
                    "org.kde.LogoutPrompt",
                    "/LogoutPrompt",
                    "org.kde.LogoutPrompt",
                    "promptReboot",
                ]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>(),
                vec![
                    "busctl",
                    "--user",
                    "call",
                    "org.kde.LogoutPrompt",
                    "/LogoutPrompt",
                    "org.kde.LogoutPrompt",
                    "promptShutDown",
                ]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>(),
            ]
        );
    }

    #[test]
    fn clear_cache_and_theme_commands_return_protocol_effects() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        let clear = activate(&json!({"id": "clear-cache"}), &cmds, &runner, false);
        assert_eq!(clear, json!({"effects": [{"type": "clear_cache"}]}));
        assert!(runner.recorded().is_empty());

        let to_dark = activate(
            &json!({"id": "toggle-dark-mode", "currentlyDark": false}),
            &cmds,
            &runner,
            false,
        );
        assert_eq!(
            to_dark,
            json!({"effects": [{"type": "set_theme", "name": "lovi-sophia"}]})
        );
        assert_eq!(runner.recorded().len(), 1);
        assert_eq!(runner.recorded()[0][0], "kapture");

        let to_light = activate(
            &json!({"id": "toggle-dark-mode", "currentlyDark": true}),
            &cmds,
            &runner,
            false,
        );
        assert_eq!(
            to_light,
            json!({"effects": [{"type": "set_theme", "name": "lovi-patricia"}]})
        );
        assert_eq!(runner.recorded().len(), 2);
        assert_eq!(runner.recorded()[1][2], "default-light");
    }

    #[test]
    fn toggle_mode_skips_pinned_theme_when_auto_colorscheme_enabled() {
        let cmds = default_commands();
        let runner = RecordingCommandRunner::default();

        let dark = activate(
            &json!({"id": "toggle-dark-mode", "currentlyDark": false}),
            &cmds,
            &runner,
            true,
        );
        // colorscheme is "auto": do not pin a named theme, but still run the kapture argv.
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

        let light = activate(
            &json!({"id": "toggle-dark-mode", "currentlyDark": true}),
            &cmds,
            &runner,
            true,
        );
        assert_eq!(light, json!({"ok": true}));
        assert_eq!(runner.recorded().len(), 2);
        assert_eq!(runner.recorded()[1][2], "default-light");
    }

    #[test]
    fn kdeglobals_luminance_detects_dark_and_light() {
        assert_eq!(
            kdeglobals_window_bg_is_dark("[Colors:Window]\nBackgroundNormal=30,30,46\n"),
            Some(true)
        );
        assert_eq!(
            kdeglobals_window_bg_is_dark("[Colors:Window]\nBackgroundNormal=245,245,245\n"),
            Some(false)
        );
    }

    struct FailingCommandRunner;

    impl CommandRunner for FailingCommandRunner {
        fn run(&self, argv: &[String]) -> Result<(), String> {
            Err(format!("'{}' failed (exit 1): missing preset", argv[0]))
        }
    }

    #[test]
    fn failed_kapture_returns_ok_false_with_no_effects() {
        let cmds = default_commands();
        let runner = FailingCommandRunner;

        let res = activate(&json!({"id": "toggle-dark-mode"}), &cmds, &runner, false);
        assert_eq!(res.get("ok"), Some(&json!(false)));
        assert!(res.get("effects").is_none());
        assert!(res
            .get("error")
            .and_then(Value::as_str)
            .unwrap()
            .contains("kapture"));
    }
}
