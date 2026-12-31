use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Auto,
    Native,
    Flatpak,
}

#[derive(Clone, Debug)]
struct ResolvedCmd {
    program: String,
    prefix_args: Vec<String>,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    resolved: Option<ResolvedCmd>,
    last_query: String,
    last_at: Option<Instant>,
    last_items: Vec<Value>,
    last_active: Option<String>,
    last_active_at: Option<Instant>,
    // Plugin-local MRU (preset names). Not persisted; resets on restart.
    mru: Vec<String>,
    last_activated: Option<String>,
}

fn merge_options(manifest_options: Option<&Value>, user_config: Option<&Value>) -> Value {
    let mut merged = match manifest_options {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    };
    if let Some(Value::Object(cfg)) = user_config {
        for (k, v) in cfg {
            // User config (plugins.<id>.*) overrides manifest defaults.
            merged.insert(k.clone(), v.clone());
        }
    }
    Value::Object(merged)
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
            let opts = req.params.get("options");
            let cfg = req.params.get("config");
            if opts.is_some() || cfg.is_some() {
                state.options = merge_options(opts, cfg);
                state.resolved = None;
            }
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            let opts = req.params.get("options");
            let cfg = req.params.get("config");
            if opts.is_some() || cfg.is_some() {
                state.options = merge_options(opts, cfg);
                state.resolved = None;
            }
            Response::ok(req.id, json!({"items": search(query, state)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing preset name"}));
            }
            let cmd = state
                .resolved
                .clone()
                .unwrap_or_else(|| resolve_cmd(&state.options));
            state.resolved = Some(cmd.clone());

            if mru_enabled(&state.options) {
                if let Some(prev) = state.last_activated.clone() {
                    if prev != name {
                        touch_mru(&mut state.mru, &prev);
                    }
                }
                state.mru.retain(|x| x != &name);
                state.last_activated = Some(name.clone());
            }
            let do_notify = notify_enabled(&state.options);
            let ok = load_preset(&cmd, &name);
            if ok {
                // Optimistically mark active so UI updates immediately; CLI/config
                // may lag behind the actual preset switch.
                state.last_active = Some(name.clone());
                state.last_active_at = Some(Instant::now());
                if do_notify {
                    let _ = notify_loaded(&name);
                }
            }
            state.last_at = None; // refresh results
            if ok {
                Response::ok(req.id, json!({"ok": true}))
            } else {
                Response::ok(
                    req.id,
                    json!({"ok": false, "error": "failed to load preset"}),
                )
            }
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
    if query.trim().is_empty() {
        return Some(String::new());
    }
    let rest = neoscope_plugin_sdk::extract_prefix(query, prefixes)?;
    Some(rest.trim_start_matches(':').trim().to_string())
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

fn sort_by_mru(names: &mut [String], mru: &[String]) {
    use std::collections::HashMap;
    let rank: HashMap<&str, usize> = mru
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    names.sort_by_key(|n| rank.get(n.as_str()).copied().unwrap_or(usize::MAX / 2));
}

fn mode_from_options(options: &Value) -> Mode {
    match options
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("auto")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "native" => Mode::Native,
        "flatpak" => Mode::Flatpak,
        _ => Mode::Auto,
    }
}

fn flatpak_app_id(options: &Value) -> String {
    options
        .get("flatpakAppId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("com.github.wwmm.easyeffects")
        .to_string()
}

fn command_override(options: &Value) -> Option<String> {
    options
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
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

fn find_flatpak() -> Option<String> {
    which("flatpak").or_else(|| {
        for p in ["/usr/bin/flatpak", "/usr/local/bin/flatpak"] {
            if PathBuf::from(p).is_file() {
                return Some(p.to_string());
            }
        }
        None
    })
}

fn resolve_cmd(options: &Value) -> ResolvedCmd {
    let mode = mode_from_options(options);
    let app_id = flatpak_app_id(options);

    if let Some(cmd) = command_override(options) {
        return ResolvedCmd {
            program: cmd,
            prefix_args: vec![],
        };
    }

    match mode {
        Mode::Native => ResolvedCmd {
            program: "easyeffects".to_string(),
            prefix_args: vec![],
        },
        Mode::Flatpak => {
            let program = find_flatpak().unwrap_or_else(|| "flatpak".to_string());
            ResolvedCmd {
                program,
                prefix_args: vec![
                    "run".to_string(),
                    "--command=easyeffects".to_string(),
                    app_id,
                ],
            }
        }
        Mode::Auto => {
            if let Some(native) = which("easyeffects") {
                return ResolvedCmd {
                    program: native,
                    prefix_args: vec![],
                };
            }
            if let Some(fp) = find_flatpak() {
                // Skip `flatpak info` probe to stay within plugin timeout; load
                // will fail gracefully if app is not installed.
                return ResolvedCmd {
                    program: fp,
                    prefix_args: vec![
                        "run".to_string(),
                        "--command=easyeffects".to_string(),
                        app_id,
                    ],
                };
            }
            // fallback: try native name anyway
            ResolvedCmd {
                program: "easyeffects".to_string(),
                prefix_args: vec![],
            }
        }
    }
}

fn run_cmd(cmd: &ResolvedCmd, args: &[&str]) -> Option<std::process::Output> {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.prefix_args);
    c.args(args);
    c.stdin(Stdio::null());
    c.output().ok()
}

fn active_preset_from_cli(cmd: &ResolvedCmd) -> Option<String> {
    let out = run_cmd(cmd, &["-a", "output"])?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if name.is_empty() || name.eq_ignore_ascii_case("none") {
        return None;
    }
    Some(name)
}

fn config_candidates(options: &Value) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = options
        .get("configPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.push(PathBuf::from(p));
    }

    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));

    if let Some(cfg) = xdg_config {
        out.push(cfg.join("easyeffects/db/easyeffectsrc"));
    }
    if let Some(h) = &home {
        out.push(h.join(".config/easyeffects/db/easyeffectsrc"));
        let app_id = flatpak_app_id(options);
        out.push(h.join(format!(
            ".var/app/{app_id}/config/easyeffects/db/easyeffectsrc"
        )));
    }
    out
}

fn active_preset_from_config(options: &Value) -> Option<String> {
    for p in config_candidates(options) {
        let Ok(text) = std::fs::read_to_string(p) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("lastLoadedOutputPreset=") {
                let name = v.trim();
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

fn active_preset(cmd: &ResolvedCmd, options: &Value) -> Option<String> {
    // CLI reflects actual loaded preset; config `lastLoadedOutputPreset` may
    // not update on `easyeffects -l`. Cache in caller keeps this cheap.
    active_preset_from_cli(cmd).or_else(|| active_preset_from_config(options))
}

fn preset_dirs(options: &Value) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(arr) = options.get("presetDirs").and_then(Value::as_array) {
        for v in arr {
            if let Some(s) = v.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    out.push(PathBuf::from(s));
                }
            }
        }
    }

    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));

    if let Some(cfg) = xdg_config.as_ref() {
        out.push(cfg.join("easyeffects/output"));
    }
    if let Some(data) = xdg_data.as_ref() {
        out.push(data.join("easyeffects/output"));
    }
    if let Some(h) = home.as_ref() {
        // explicit common defaults (in case XDG vars are unusual)
        out.push(h.join(".config/easyeffects/output"));
        out.push(h.join(".local/share/easyeffects/output"));
        let app_id = flatpak_app_id(options);
        out.push(h.join(format!(".var/app/{app_id}/config/easyeffects/output")));
        out.push(h.join(format!(".var/app/{app_id}/data/easyeffects/output")));
    }
    // dedupe paths while preserving order
    let mut seen = BTreeSet::new();
    out.retain(|p| seen.insert(p.to_string_lossy().to_string()));
    out
}

fn list_presets(options: &Value) -> Vec<String> {
    let mut names = BTreeSet::new();
    for dir in preset_dirs(options) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let name = stem.trim();
                if !name.is_empty() {
                    names.insert(name.to_string());
                }
            }
        }
    }
    names.into_iter().collect()
}

fn notify_enabled(options: &Value) -> bool {
    options
        .get("notify")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

fn notify_loaded(name: &str) -> bool {
    let out = Command::new("notify-send")
        .args([
            "--app-name=EasyEffects",
            "EasyEffects Preset",
            &format!("Loaded: {name}"),
        ])
        .stdin(Stdio::null())
        .output();
    matches!(out, Ok(o) if o.status.success())
}

fn load_preset(cmd: &ResolvedCmd, name: &str) -> bool {
    let out = run_cmd(cmd, &["-l", name]);
    matches!(out, Some(o) if o.status.success())
}

fn mru_enabled(options: &Value) -> bool {
    options.get("mru").and_then(Value::as_bool).unwrap_or(false)
}

fn search(query: &str, state: &mut State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
        return vec![];
    };

    // Short cache to avoid repeated filesystem/CLI work while typing.
    if let Some(last_at) = state.last_at {
        if state.last_query == rest && last_at.elapsed() < Duration::from_millis(500) {
            return state.last_items.clone();
        }
    }

    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(15)
        .max(1) as usize;

    let cmd = state.resolved.clone().unwrap_or_else(|| {
        let r = resolve_cmd(&state.options);
        state.resolved = Some(r.clone());
        r
    });

    let active = if let Some(at) = state.last_active_at {
        if at.elapsed() < Duration::from_secs(5) {
            state.last_active.clone()
        } else {
            let a = active_preset(&cmd, &state.options);
            state.last_active = a.clone();
            state.last_active_at = Some(Instant::now());
            a
        }
    } else {
        let a = active_preset(&cmd, &state.options);
        state.last_active = a.clone();
        state.last_active_at = Some(Instant::now());
        a
    };
    let mut names = list_presets(&state.options);
    let needle = rest.to_lowercase();
    if !needle.is_empty() {
        names.retain(|n| n.to_lowercase().contains(&needle));
    }

    // Active preset first; then MRU (if enabled) or alphabetical.
    let use_mru = mru_enabled(&state.options);
    if use_mru {
        sort_by_mru(&mut names, &state.mru);
    } else {
        names.sort_by_key(|a| a.to_lowercase());
    }
    names.sort_by(|a, b| {
        let aa = active.as_ref().is_some_and(|x| x == a);
        let bb = active.as_ref().is_some_and(|x| x == b);
        bb.cmp(&aa)
    });

    let mut out = Vec::new();
    for name in names.into_iter().take(limit) {
        let is_active = active.as_ref().is_some_and(|x| x == &name);
        let badge = if is_active { "active" } else { "preset" };
        let subtitle = if is_active {
            "Output preset · active · Enter: load"
        } else {
            "Output preset · Enter: load"
        };
        out.push(json!({
            "title": name,
            "subtitle": subtitle,
            "badge": badge,
            "kind": "action",
            "icon": "audio-speakers",
            "ui": {
                "row": {
                    "badgeTone": if is_active { "success" } else { "muted" }
                }
            },
            "plugin": "easyeffects-presets",
            "payload": {"name": name, "active": is_active},
            "actions": []
        }));
    }

    state.last_query = rest;
    state.last_at = Some(Instant::now());
    state.last_items = out.clone();
    out
}
