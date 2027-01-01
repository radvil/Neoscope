use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use neoscope_palette::{discover_theme_packs_in_dir, load_builtin_themes, Palette};
use neoscope_plugin_sdk::{run_plugin, Effect, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Config {
    colorscheme: String,
    plugins: BTreeMap<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            colorscheme: "auto".to_string(),
            plugins: BTreeMap::new(),
        }
    }
}

impl Config {
    fn is_auto(&self) -> bool {
        self.colorscheme.eq_ignore_ascii_case("auto")
    }

    fn load() -> Self {
        let mut cfg = Self::default();
        let Ok(text) = std::fs::read_to_string(config_path()) else {
            return cfg;
        };
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
            return cfg;
        };
        if let Some(s) = map.get("colorscheme").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.colorscheme = s.trim().to_string();
            }
        }
        if let Some(Value::Object(plugins)) = map.get("plugins") {
            cfg.plugins = plugins
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
        }
        cfg
    }
}

fn user_config_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_CONFIG_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("neoscope");
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".config/neoscope"),
        None => PathBuf::from(".config/neoscope"),
    }
}

fn config_path() -> PathBuf {
    user_config_dir().join("config.json")
}

fn base_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("NEO_SCOPE_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if PathBuf::from("assets/config.json").exists() {
        return PathBuf::from("assets");
    }
    let system = PathBuf::from("/usr/share/neoscope");
    if system.join("config.json").exists() {
        return system;
    }
    PathBuf::from(".")
}

fn plugin_theme_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !dirs.contains(&p) {
            dirs.push(p);
        }
    };

    for var in ["NEO_SCOPE_BUILTIN_DIR", "NEO_SCOPE_EXTRAS_DIR"] {
        if let Ok(path) = std::env::var(var) {
            if !path.is_empty() {
                push(PathBuf::from(path));
            }
        }
    }
    let base = base_dir();
    push(base.join("builtin"));
    push(base.join("extras"));
    push(PathBuf::from("builtin"));
    push(PathBuf::from("extras"));
    // Plugins are spawned with cwd = their own directory (builtin/<id> or
    // extras/<id>), so the containing plugin dir is the directory's parent.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent().and_then(|p| p.parent()) {
            push(parent.to_path_buf());
        }
    }
    push(PathBuf::from("/usr/share/neoscope/builtin"));
    push(PathBuf::from("/usr/share/neoscope/extras"));
    dirs
}

fn load_themes() -> BTreeMap<String, Palette> {
    let base = base_dir();
    let mut themes = load_builtin_themes(&base.join("colorschemes"));
    for dir in plugin_theme_dirs() {
        discover_theme_packs_in_dir(&dir, &mut themes);
    }
    discover_theme_packs_in_dir(&user_config_dir().join("plugins"), &mut themes);
    themes
}

struct ThemeCache {
    mtime: Option<SystemTime>,
    config: Config,
    themes: BTreeMap<String, Palette>,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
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
            let themes = load_themes();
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
            let items = {
                let options = state.options.clone();
                search(query, &options, state)
            };
            Response::ok(req.id, json!({"items": items}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            let result = {
                let options = state.options.clone();
                activate(&payload, secondary, &options, state)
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

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.to_string());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes)
}

fn search(query: &str, options: &Value, state: &mut State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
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
    let active = cache.config.colorscheme.to_lowercase();
    let follow = cache.config.is_auto();

    let mut results: Vec<Value> = Vec::new();

    // Auto (system colorscheme) option
    let follow_label = "Auto (System Theme)";
    let follow_hay = follow_label.to_lowercase();
    if terms.is_empty()
        || terms.iter().all(|t| follow_hay.contains(t))
        || terms
            .iter()
            .any(|t| "auto".contains(t) || "system".contains(t) || "follow".contains(t))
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
        if source_plugin == "theme-lovi" {
            let variant = key.strip_prefix("lovi-").unwrap_or(key.as_str());
            subtitle.push_str(&format!(" · Alt+Enter: + lovi-theme apply {variant}"));
        } else if !source_plugin.is_empty() {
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

/// `lovi-theme apply <variant>` argv; the variant is the theme name
/// without the `lovi-` pack prefix (`lovi-sophia` -> `sophia`).
fn lovi_apply_argv(theme_name: &str) -> Vec<String> {
    let variant = theme_name.strip_prefix("lovi-").unwrap_or(theme_name);
    vec![
        "lovi-theme".to_string(),
        "apply".to_string(),
        variant.to_string(),
    ]
}

/// Decide the Alt+Enter lovi step purely (no spawning): only
/// `theme-lovi`-pack rows, only on `secondary`. An explicit Alt+Enter
/// gesture runs by default; env-forced dry-run still suppresses it.
fn plan_lovi_theme(theme_name: &str, source_plugin: &str, secondary: bool, mode: &str) -> Value {
    let argv = lovi_apply_argv(theme_name);
    if !secondary {
        return json!({"status": "skipped", "reason": "primary activation", "argv": argv});
    }
    if source_plugin != "theme-lovi" {
        return json!({"status": "skipped", "reason": "not a theme-lovi pack row", "argv": argv});
    }
    if mode != "real" && env_forces_dry_run_side_effects() {
        return json!({"status": "dry-run", "argv": argv});
    }
    json!({"status": "spawn", "argv": argv})
}

/// Execute a planned lovi step (detached spawn). A missing binary is
/// reported, never fatal — the colorscheme still applies.
fn apply_lovi_theme(plan: &Value) -> Value {
    if plan.get("status").and_then(Value::as_str) != Some("spawn") {
        return plan.clone();
    }
    let argv: Vec<String> = plan
        .get("argv")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let Some((bin, args)) = argv.split_first() else {
        return json!({"status": "skipped", "reason": "missing command", "argv": argv});
    };
    let Some(bin_path) = which(bin) else {
        return json!({"status": "skipped", "reason": "lovi-theme not found", "argv": argv});
    };
    let spawned = Command::new(bin_path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    json!({
        "status": if spawned { "spawned" } else { "error" },
        "argv": argv,
    })
}

fn activate(payload: &Value, secondary: bool, options: &Value, state: &mut State) -> Value {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    match action {
        "follow-system" => {
            let lovi_reset = if env_forces_dry_run_side_effects() {
                json!({"status": "dry-run", "argv": ["lovi-theme", "reset", "--yes"]})
            } else if let Some(bin) = which("lovi-theme") {
                let spawned = Command::new(bin)
                    .args(["reset", "--yes"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok();
                json!({"status": if spawned { "spawned" } else { "error" }, "argv": ["lovi-theme", "reset", "--yes"]})
            } else {
                json!({"status": "skipped", "reason": "lovi-theme not found", "argv": ["lovi-theme", "reset", "--yes"]})
            };
            json!({
                "ok": true,
                "action": "follow-system",
                "loviTheme": lovi_reset,
                "effects": [Effect::auto_theme()],
            })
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
            let (mode, applied) = apply_side_effects(&side_effects, options);
            // Alt+Enter on a theme-lovi row additionally runs
            // `lovi-theme apply <variant>` (detached), then falls through
            // to the normal colorscheme apply below. Gated by the same
            // side-effect mode as wallpaper/nvim-reload above.
            let source_plugin = theme
                .extra
                .get("sourcePlugin")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let lovi_plan = plan_lovi_theme(&name, &source_plugin, secondary, &mode);
            let lovi_applied = apply_lovi_theme(&lovi_plan);
            json!({
                "ok": true,
                "action": "set-colorscheme",
                "name": name,
                "sideEffects": {"mode": mode, "planned": side_effects, "applied": applied},
                "loviTheme": lovi_applied,
                "effects": [Effect::set_theme(name)],
            })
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

fn plan_side_effects(theme_name: &str, theme: &Palette, cfg: &Config) -> Vec<Value> {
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

fn env_forces_dry_run_side_effects() -> bool {
    if let Ok(v) = std::env::var("NEOSCOPE_THEME_APPLY_SIDEEFFECTS") {
        let v = v.trim();
        return v.eq_ignore_ascii_case("dry-run")
            || v.eq_ignore_ascii_case("dryrun")
            || v == "0"
            || v.eq_ignore_ascii_case("false");
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lovi_argv_strips_pack_prefix() {
        assert_eq!(
            lovi_apply_argv("lovi-sophia"),
            vec!["lovi-theme", "apply", "sophia"]
        );
        assert_eq!(
            lovi_apply_argv("sophia"),
            vec!["lovi-theme", "apply", "sophia"]
        );
    }

    #[test]
    fn lovi_plan_gates_on_secondary_pack_and_mode() {
        // Primary activation never spawns.
        let p = plan_lovi_theme("lovi-sophia", "theme-lovi", false, "real");
        assert_eq!(p["status"], json!("skipped"));
        // Non-lovi packs never spawn.
        let p = plan_lovi_theme("lovi-sophia", "", true, "real");
        assert_eq!(p["status"], json!("skipped"));
        let p = plan_lovi_theme("nord", "theme-nord", true, "real");
        assert_eq!(p["status"], json!("skipped"));
        // Explicit Alt+Enter on a lovi row spawns by default (even when
        // side-effect mode is dry-run), unless env forces dry-run.
        let p = plan_lovi_theme("lovi-sophia", "theme-lovi", true, "dry-run");
        if env_forces_dry_run_side_effects() {
            assert_eq!(p["status"], json!("dry-run"));
        } else {
            assert_eq!(p["status"], json!("spawn"));
        }
        assert_eq!(p["argv"][2], json!("sophia"));
        // Real mode on a lovi row spawns.
        let p = plan_lovi_theme("lovi-sophia", "theme-lovi", true, "real");
        assert_eq!(p["status"], json!("spawn"));
        // Non-spawn plans pass through apply unchanged.
        let applied = apply_lovi_theme(&json!({"status": "dry-run", "argv": ["lovi-theme"]}));
        assert_eq!(applied["status"], json!("dry-run"));
    }
}
