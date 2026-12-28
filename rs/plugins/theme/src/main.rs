use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use neoscope_core::config::{load_user_map, save_user_map, Config};
use neoscope_core::palette::{load_theme_registry, Palette};
use neoscope_core::paths::config_path;
use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Map, Value};

struct ThemeCache {
    mtime: Option<SystemTime>,
    config: Config,
    themes: BTreeMap<String, Palette>,
}

#[derive(Default)]
struct State {
    options: Value,
    cache: Option<ThemeCache>,
}

fn config_mtime() -> Option<SystemTime> {
    std::fs::metadata(config_path())
        .and_then(|m| m.modified())
        .ok()
}

impl State {
    fn refresh(&mut self) -> &ThemeCache {
        let mtime = config_mtime();
        let stale = self.cache.as_ref().is_none_or(|c| c.mtime != mtime);
        if stale {
            let config = Config::load();
            let themes = load_theme_registry(&config);
            self.cache = Some(ThemeCache {
                mtime,
                config,
                themes,
            });
        }
        self.cache.as_ref().expect("theme cache initialized")
    }
}

fn main() {
    let mut state = State::default();
    run_plugin(|req| handle(req, &mut state));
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
            let items = {
                let options = state.options.clone();
                search(query, &options, state)
            };
            Response::ok(req.id, json!({"items": items}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            let result = {
                let options = state.options.clone();
                activate(&payload, &options, state)
            };
            state.cache = None;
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

fn search(query: &str, options: &Value, state: &mut State) -> Vec<Value> {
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

    let cache = state.refresh();
    let active = cache.config.active_colorscheme.to_lowercase();
    let follow = cache.config.follow_system;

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

    let themes = &cache.themes;
    for (key, palette) in themes {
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

fn activate(payload: &Value, options: &Value, state: &mut State) -> Value {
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
            let cache = state.refresh();
            let Some(theme) = cache.themes.get(&name.to_lowercase()).cloned() else {
                return json!({"ok": false, "error": "unknown colorscheme"});
            };
            let side_effects = plan_side_effects(&name, &theme, &cache.config);
            map.insert("followSystem".to_string(), Value::Bool(false));
            map.insert("activeColorscheme".to_string(), Value::String(name.clone()));
            match save_user_map(&path, &map) {
                Ok(()) => {
                    let (mode, applied) = apply_side_effects(&side_effects, options);
                    json!({
                        "ok": true,
                        "action": "set-colorscheme",
                        "name": name,
                        "sideEffects": {"mode": mode, "planned": side_effects, "applied": applied}
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        _ => json!({"ok": false, "error": "unknown action"}),
    }
}

#[derive(Clone, Debug)]
struct PlannedAction {
    kind: String,
    command: Vec<String>,
    detail: String,
}

fn plan_side_effects(
    theme_name: &str,
    theme: &neoscope_core::palette::Palette,
    cfg: &Config,
) -> Vec<Value> {
    let mut actions: Vec<PlannedAction> = Vec::new();
    let source_plugin = theme
        .extra
        .get("sourcePlugin")
        .and_then(Value::as_str)
        .unwrap_or("");
    let side = theme
        .extra
        .get("sideEffects")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    // Wallpaper action (metadata only; default dry-run).
    let wallpaper = side
        .get("wallpaper")
        .cloned()
        .or_else(|| theme.extra.get("wallpaper").cloned());
    if let Some(wp) = wallpaper {
        if let Some(action) = plan_wallpaper_action(&wp) {
            actions.push(action);
        }
    }

    // Neovim reload action (only when explicitly configured/declared).
    let nvim = side.get("nvimReload").cloned();
    let variant = nvim
        .as_ref()
        .and_then(|v| v.get("variant"))
        .and_then(Value::as_str)
        .unwrap_or(theme_name)
        .to_string();
    let template = nvim
        .as_ref()
        .and_then(|v| v.get("command"))
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or_else(|| {
            theme
                .extra
                .get("nvimReloadCommand")
                .and_then(Value::as_str)
                .map(|s| s.to_string())
        })
        .or_else(|| {
            cfg.plugins
                .get(source_plugin)
                .and_then(Value::as_object)
                .and_then(|o| o.get("nvimReloadCommand"))
                .and_then(Value::as_str)
                .map(|s| s.to_string())
        });
    // Also support default lovi variant reload when sideEffects.nvimReload exists
    // but command omitted.
    let template = template.or_else(|| {
        if nvim.is_some() {
            Some("LoviReload {variant}".to_string())
        } else {
            None
        }
    });
    if let Some(template) = template {
        let command = template
            .replace("{variant}", &variant)
            .replace("{name}", theme_name);
        if !command.trim().is_empty() {
            actions.push(PlannedAction {
                kind: "nvim-reload".to_string(),
                command: vec![
                    "nvim".to_string(),
                    "--server".to_string(),
                    "<socket>".to_string(),
                    "--remote-expr".to_string(),
                    format!("execute('{command}')"),
                ],
                detail: command,
            });
        }
    }

    actions
        .into_iter()
        .map(|a| {
            json!({
                "kind": a.kind,
                "command": a.command,
                "detail": a.detail,
            })
        })
        .collect()
}

fn plan_wallpaper_action(wp: &Value) -> Option<PlannedAction> {
    let obj = wp.as_object()?;
    let path = obj
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let cmd = obj.get("command").and_then(Value::as_array);
    if let Some(arr) = cmd {
        let command: Vec<String> = arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.replace("{path}", &path))
            .collect();
        if !command.is_empty() {
            return Some(PlannedAction {
                kind: "wallpaper".to_string(),
                detail: path,
                command,
            });
        }
    }
    if path.is_empty() {
        return None;
    }
    Some(PlannedAction {
        kind: "wallpaper".to_string(),
        detail: path.clone(),
        command: vec!["plasma-apply-wallpaperimage".to_string(), path],
    })
}

fn side_effects_mode(options: &Value) -> String {
    // Explicit env override wins (real/dry-run). Default is dry-run.
    if let Ok(v) = std::env::var("NEOSCOPE_THEME_APPLY_SIDEEFFECTS") {
        let v = v.trim();
        if v.eq_ignore_ascii_case("real") || v == "1" || v.eq_ignore_ascii_case("true") {
            return "real".to_string();
        }
        if v.eq_ignore_ascii_case("dry-run")
            || v.eq_ignore_ascii_case("dryrun")
            || v == "0"
            || v.eq_ignore_ascii_case("false")
        {
            return "dry-run".to_string();
        }
    }
    // Config/plugin option (default false => dry-run).
    let opt = options
        .get("applySideEffects")
        .or_else(|| options.get("sideEffectsMode"));
    match opt {
        Some(Value::Bool(true)) => "real".to_string(),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("real") => "real".to_string(),
        _ => "dry-run".to_string(),
    }
}

fn apply_side_effects(planned: &[Value], options: &Value) -> (String, Vec<Value>) {
    let mode = side_effects_mode(options);
    if mode != "real" {
        let applied: Vec<Value> = planned
            .iter()
            .map(|p| {
                json!({
                    "kind": p.get("kind").cloned().unwrap_or(Value::Null),
                    "status": "dry-run",
                    "command": p.get("command").cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        return (mode, applied);
    }

    let mut applied = Vec::new();
    for p in planned {
        let kind = p.get("kind").and_then(Value::as_str).unwrap_or("");
        let result = match kind {
            "wallpaper" => apply_wallpaper_real(p),
            "nvim-reload" => apply_nvim_reload_real(p),
            _ => json!({"kind": kind, "status": "skipped"}),
        };
        applied.push(result);
    }
    (mode, applied)
}

fn apply_wallpaper_real(p: &Value) -> Value {
    let cmd = p
        .get("command")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let argv: Vec<String> = cmd
        .iter()
        .filter_map(Value::as_str)
        .map(|s| s.to_string())
        .collect();
    if argv.is_empty() {
        return json!({"kind":"wallpaper","status":"skipped","reason":"missing command"});
    }
    // Only execute explicit allowlisted wallpaper command.
    if argv[0] != "plasma-apply-wallpaperimage" {
        return json!({"kind":"wallpaper","status":"skipped","reason":"command not allowlisted"});
    }
    let path = argv.get(1).cloned().unwrap_or_default();
    if path.is_empty() || !std::path::Path::new(&path).is_file() {
        return json!({"kind":"wallpaper","status":"skipped","reason":"wallpaper path missing"});
    }
    let Some(bin) = which(&argv[0]) else {
        return json!({"kind":"wallpaper","status":"skipped","reason":"command not found"});
    };
    let ok = Command::new(bin)
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    json!({"kind":"wallpaper","status": if ok {"spawned"} else {"error"}, "command": argv})
}

fn apply_nvim_reload_real(p: &Value) -> Value {
    let detail = p
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if detail.trim().is_empty() {
        return json!({"kind":"nvim-reload","status":"skipped","reason":"missing command"});
    }
    let Some(nvim) = which("nvim") else {
        return json!({"kind":"nvim-reload","status":"skipped","reason":"nvim not found"});
    };
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe_uid())));
    let pattern = runtime.join("nvim.*.0");
    let mut sent = 0usize;
    let mut sockets = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&runtime) {
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy().to_string();
            if !(name.starts_with("nvim.") && name.ends_with(".0")) {
                continue;
            }
            let sock = e.path();
            if !sock.exists() {
                continue;
            }
            if !is_interactive_nvim_socket(&name) {
                continue;
            }
            let expr = format!("execute('{detail}')");
            let ok = Command::new(&nvim)
                .args(["--server", &sock.to_string_lossy(), "--remote-expr", &expr])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok();
            sockets.push(sock.to_string_lossy().to_string());
            if ok {
                sent += 1;
            }
        }
    }
    let _ = pattern; // keep intent obvious
    json!({"kind":"nvim-reload","status":"spawned","detail": detail, "sockets": sockets, "sent": sent})
}

fn is_interactive_nvim_socket(name: &str) -> bool {
    // socket name: nvim.{pid}.0
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 3 {
        return true;
    }
    let pid = parts[1];
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let cmd = String::from_utf8_lossy(&cmdline);
    !cmd.contains("--headless")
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

fn unsafe_uid() -> u32 {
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
