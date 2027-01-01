use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{run_plugin, ActivateReply, Effect, Request, Response};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
struct PluginEntry {
    id: String,
    name: String,
    description: String,
    prefixes: Vec<String>,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    cache_at: Option<Instant>,
    cache: Vec<PluginEntry>,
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
            state.cache_at = None;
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
            Response::ok(req.id, activate(&payload, secondary))
        }
        "clear_cache" => {
            state.cache_at = None;
            Response::ok(req.id, json!({"cleared": true}))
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
        .unwrap_or(30)
        .max(1) as usize;
    refresh_cache(state);
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    let mut out = Vec::new();
    for plugin in &state.cache {
        for prefix in &plugin.prefixes {
            if out.len() >= limit {
                break;
            }
            let hay = format!(
                "{} {} {}",
                prefix.to_lowercase(),
                plugin.name.to_lowercase(),
                plugin.description.to_lowercase()
            );
            if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
                continue;
            }
            out.push(row_for(plugin, prefix));
        }
    }
    out
}

fn row_for(plugin: &PluginEntry, prefix: &str) -> Value {
    let description = short_description(&plugin.description);
    let subtitle = if description.is_empty() {
        plugin.name.clone()
    } else {
        format!("{} — {}", plugin.name, description)
    };
    json!({
        "kind": "ls",
        "plugin": "ls",
        "provider": "ls",
        "title": prefix,
        "subtitle": subtitle,
        "icon": "ls.svg",
        "searchBarIcon": "ls.svg",
        "uiSlot": "",
        "payload": {
            "prefix": prefix,
            "plugin": plugin.id,
        }
    })
}

fn short_description(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut out = String::new();
    for ch in first.chars() {
        if out.chars().count() >= 90 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn activate(payload: &Value, secondary: bool) -> Value {
    let prefix = payload
        .get("prefix")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if prefix.is_empty() {
        return json!({"ok": false, "error": "missing prefix"});
    }
    if secondary {
        let ok = neoscope_plugin_sdk::copy_to_clipboard(prefix);
        return json!({"ok": ok});
    }
    ActivateReply::effects(vec![Effect::set_query(prefix)]).into_value()
}

fn refresh_cache(state: &mut State) {
    if let Some(at) = state.cache_at {
        if at.elapsed() < Duration::from_secs(2) {
            return;
        }
    }
    let config_path = user_config_path();
    let disabled = disabled_plugin_ids(&config_path);
    state.cache = scan_plugins(
        &builtin_dirs(),
        &extras_dirs(),
        &user_plugins_dir(),
        &disabled,
    );
    state.cache_at = Some(Instant::now());
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("neoscope")
}

fn user_plugins_dir() -> PathBuf {
    config_root().join("plugins")
}

fn user_config_path() -> PathBuf {
    config_root().join("config.json")
}

fn push_unique(dirs: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.as_os_str().is_empty() && !dirs.contains(&path) {
        dirs.push(path);
    }
}

fn base_from_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // <share>/neoscope/<builtin|extras>/<id>/<bin>
    let kind_dir = exe.parent()?.parent()?;
    kind_dir.parent().map(Path::to_path_buf)
}

fn base_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("NEO_SCOPE_DIR") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    base_from_exe()
}

fn builtin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = std::env::var("NEO_SCOPE_BUILTIN_DIR") {
        if !dir.is_empty() {
            push_unique(&mut dirs, PathBuf::from(dir));
        }
    }
    if let Some(base) = base_dir() {
        push_unique(&mut dirs, base.join("builtin"));
    }
    push_unique(&mut dirs, PathBuf::from("builtin"));
    push_unique(&mut dirs, PathBuf::from("/usr/share/neoscope/builtin"));
    dirs
}

fn extras_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = std::env::var("NEO_SCOPE_EXTRAS_DIR") {
        if !dir.is_empty() {
            push_unique(&mut dirs, PathBuf::from(dir));
        }
    }
    if let Some(base) = base_dir() {
        push_unique(&mut dirs, base.join("extras"));
    }
    push_unique(&mut dirs, PathBuf::from("extras"));
    push_unique(&mut dirs, PathBuf::from("/usr/share/neoscope/extras"));
    dirs
}

fn read_manifest(path: &Path) -> Option<(String, String, String, Vec<String>, bool)> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let obj = value.as_object()?;
    let id = obj.get("id").and_then(Value::as_str)?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prefixes = obj
        .get("commandPrefixes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    Some((id, name, description, prefixes, enabled))
}

fn scan_manifest_dir(dir: &Path, into: &mut BTreeMap<String, PluginEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        if !entry.path().is_dir() {
            continue;
        }
        let manifest = entry.path().join("plugin.json");
        let Some((id, name, description, prefixes, enabled)) = read_manifest(&manifest) else {
            continue;
        };
        if !enabled || prefixes.is_empty() {
            continue;
        }
        into.insert(
            id.clone(),
            PluginEntry {
                id,
                name,
                description,
                prefixes,
            },
        );
    }
}

fn scan_plugins(
    builtin_dirs: &[PathBuf],
    extras_dirs: &[PathBuf],
    user_dir: &Path,
    disabled: &HashSet<String>,
) -> Vec<PluginEntry> {
    let mut builtin_ids: HashSet<String> = HashSet::new();
    for dir in builtin_dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.filter_map(Result::ok) {
                if !entry.path().is_dir() {
                    continue;
                }
                if let Some((id, ..)) = read_manifest(&entry.path().join("plugin.json")) {
                    builtin_ids.insert(id);
                }
            }
        }
    }

    let mut found: BTreeMap<String, PluginEntry> = BTreeMap::new();
    for dir in extras_dirs {
        scan_manifest_dir(dir, &mut found);
    }
    // User-installed extras override bundled copies of the same id.
    scan_manifest_dir(user_dir, &mut found);

    found
        .into_values()
        .filter(|p| !builtin_ids.contains(&p.id) && !disabled.contains(&p.id))
        .collect()
}

fn plugin_disabled(value: &Value) -> bool {
    match value {
        Value::Bool(b) => !*b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => {
            let lower = s.trim().to_ascii_lowercase();
            lower.is_empty() || lower == "false" || lower == "0" || lower == "no" || lower == "off"
        }
        Value::Null => true,
        _ => false,
    }
}

fn disabled_plugin_ids(config_path: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(text) = std::fs::read_to_string(config_path) else {
        return out;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return out;
    };
    let Some(plugins) = value.get("plugins").and_then(Value::as_object) else {
        return out;
    };
    for (id, section) in plugins {
        if let Some(enabled) = section.as_object().and_then(|o| o.get("enabled")) {
            if plugin_disabled(enabled) {
                out.insert(id.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "neoscope-ls-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_plugin(base: &Path, id: &str, name: &str, prefixes: &[&str], enabled: bool) {
        let dir = base.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "id": id,
            "name": name,
            "description": format!("{name} description"),
            "api": 4,
            "enabled": enabled,
            "commandPrefixes": prefixes,
        });
        std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    }

    #[test]
    fn lists_extras_prefixes_only_and_excludes_builtin() {
        let root = temp_root("scan");
        let builtin = root.join("builtin");
        let extras = root.join("extras");
        let user = root.join("user");
        write_plugin(&builtin, "emoji", "Emoji", &["/emoji"], true);
        write_plugin(&extras, "tmux", "Tmux Sessions", &["/tmux", "/mx"], true);
        write_plugin(&extras, "emoji", "Emoji Extra", &["/emoji"], true);
        write_plugin(&extras, "noprefix", "No Prefix", &[], true);
        write_plugin(&extras, "off", "Disabled", &["/off"], false);
        // User copy overrides the bundled extras copy of tmux.
        write_plugin(&user, "tmux", "Tmux (user)", &["/tmux2"], true);

        let plugins = scan_plugins(
            std::slice::from_ref(&builtin),
            std::slice::from_ref(&extras),
            &user,
            &HashSet::new(),
        );
        let ids: Vec<&str> = plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["tmux"]);
        assert_eq!(plugins[0].name, "Tmux (user)");
        assert_eq!(plugins[0].prefixes, vec!["/tmux2".to_string()]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn disabled_config_ids_are_excluded() {
        let root = temp_root("disabled");
        let extras = root.join("extras");
        write_plugin(&extras, "tmux", "Tmux", &["/tmux"], true);
        write_plugin(&extras, "window", "Window", &["/w"], true);
        let config = root.join("config.json");
        std::fs::write(
            &config,
            json!({"plugins": {"window": {"enabled": false}, "tmux": {"enabled": true}}})
                .to_string(),
        )
        .unwrap();
        let disabled = disabled_plugin_ids(&config);
        let plugins = scan_plugins(
            &[],
            std::slice::from_ref(&extras),
            &root.join("no-user"),
            &disabled,
        );
        let ids: Vec<&str> = plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["tmux"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rows_have_prefix_title_and_description_subtitle() {
        let plugin = PluginEntry {
            id: "tmux".to_string(),
            name: "Tmux Sessions".to_string(),
            description: "Jump to tmux sessions.".to_string(),
            prefixes: vec!["/tmux".to_string(), "/mx".to_string()],
        };
        let row = row_for(&plugin, "/tmux");
        assert_eq!(row["title"], json!("/tmux"));
        assert_eq!(
            row["subtitle"],
            json!("Tmux Sessions — Jump to tmux sessions.")
        );
        assert_eq!(row["payload"]["prefix"], json!("/tmux"));
        assert_eq!(row["plugin"], json!("ls"));
    }

    #[test]
    fn activate_applies_prefix_or_copies() {
        let primary = activate(&json!({"prefix": "/ssh"}), false);
        assert_eq!(
            primary,
            json!({"effects": [{"type": "set_query", "query": "/ssh"}]})
        );
        assert_eq!(
            activate(&json!({"prefix": ""}), false),
            json!({"ok": false, "error": "missing prefix"})
        );
    }

    #[test]
    fn short_description_truncates_first_line() {
        let long = format!("{}\nsecond line", "a".repeat(200));
        let out = short_description(&long);
        assert_eq!(out.chars().count(), 91);
        assert!(out.ends_with('…'));
        assert!(out.starts_with("aaaa"));
    }
}
