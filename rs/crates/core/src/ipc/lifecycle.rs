//! Daemon reload, plugin cache clearing, and theme effect persistence.

use std::sync::Mutex;

use serde_json::{json, Value};

use super::{lock_state, DaemonState};
use crate::apps;
use crate::config::Config;
use crate::plugin_host;
use crate::plugins;

pub(super) fn handle_reload_unlocked(state: &Mutex<DaemonState>) -> (Value, bool, u64) {
    let mut evicted = Vec::new();
    {
        let mut st = lock_state(state);
        st.reload_generation = st.reload_generation.wrapping_add(1);
        for (_, mut session) in st.plugin_sessions.drain() {
            if let Some(proc) = session.proc.take() {
                evicted.push(proc);
            }
        }
    }
    for mut proc in evicted {
        let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    }
    let config = Config::load();
    let apps = apps::load_desktop_apps();
    let plugins = plugins::discover_plugins(&config);
    let mut st = lock_state(state);
    st.config = config;
    st.apps = apps;
    st.plugins = plugins;
    let resp = json!({
        "ok": true,
        "reloaded": true,
        "apps": st.apps.len(),
        "plugins": st.plugins.len()
    });
    (resp, st.visible, st.version)
}

struct ClearCachePluginSpec {
    plugin_id: String,
    plugin_dir: std::path::PathBuf,
    exec: String,
    section: Value,
    options: Value,
}

pub(super) fn handle_clear_cache_unlocked(state: &Mutex<DaemonState>) -> (Value, bool, u64) {
    let specs: Vec<ClearCachePluginSpec> = {
        let st = lock_state(state);
        st.plugins
            .iter()
            .filter(|p| p.manifest.enabled && p.manifest.exec.is_some())
            .filter_map(|p| {
                let exec = p.manifest.exec.clone()?;
                Some(ClearCachePluginSpec {
                    plugin_id: p.manifest.id.clone(),
                    plugin_dir: p.dir.clone(),
                    exec,
                    section: st
                        .config
                        .plugins
                        .get(&p.manifest.id)
                        .cloned()
                        .unwrap_or_else(|| Value::Object(Default::default())),
                    options: p
                        .manifest
                        .raw
                        .get("options")
                        .cloned()
                        .unwrap_or_else(|| Value::Object(Default::default())),
                })
            })
            .collect()
    };
    let mut cleared: Vec<Value> = Vec::new();
    for spec in specs {
        let (mut proc, gate) = match super::search::acquire_plugin_proc(
            state,
            &spec.plugin_id,
            &spec.plugin_dir,
            &spec.exec,
            &spec.section,
            &spec.options,
        ) {
            Ok(v) => v,
            Err(e) => {
                cleared.push(json!({"plugin": spec.plugin_id, "ok": false, "error": e}));
                continue;
            }
        };
        let result = proc.clear_cache(plugin_host::DEFAULT_TIMEOUT);
        match result {
            Ok(result) => {
                let _ = super::search::finish_plugin_run(state, &spec.plugin_id, &gate, proc);
                cleared.push(json!({"plugin": spec.plugin_id, "ok": true, "result": result}));
            }
            Err(e) => {
                let unsupported = e.contains("unknown_method") || e.contains("unknown method");
                if unsupported {
                    let _ = super::search::finish_plugin_run(state, &spec.plugin_id, &gate, proc);
                    cleared.push(json!({"plugin": spec.plugin_id, "ok": true, "supported": false}));
                } else {
                    let _ = super::search::fail_plugin_run(state, &spec.plugin_id, &gate, proc);
                    cleared.push(json!({"plugin": spec.plugin_id, "ok": false, "error": e}));
                }
            }
        }
    }
    let apps = apps::load_desktop_apps();
    let mut st = lock_state(state);
    st.apps = apps;
    let resp = json!({"ok": true, "cleared": cleared, "apps": st.apps.len()});
    (resp, st.visible, st.version)
}

/// Persist `activeColorscheme = name` (`followSystem = false`) or
/// `followSystem = true` in `config_path`, reload `DaemonState::config`,
/// bump `state_seq`, and return `(visible, version)`.
pub(super) fn apply_set_theme_effect_at(
    state: &Mutex<DaemonState>,
    config_path: &std::path::Path,
    name: Option<&str>,
    follow_system: bool,
) -> Result<(bool, u64), String> {
    let mut map = crate::config::load_user_map(config_path)?;
    if follow_system {
        map.insert("followSystem".to_string(), Value::Bool(true));
    } else {
        let trimmed = name.unwrap_or("").trim();
        if trimmed.is_empty() {
            return Err("set_theme effect requires a non-empty name".to_string());
        }
        map.insert("followSystem".to_string(), Value::Bool(false));
        map.insert(
            "activeColorscheme".to_string(),
            Value::String(trimmed.to_string()),
        );
    }
    crate::config::save_user_map(config_path, &map)?;

    let config = Config::load_from(config_path);
    let mut st = lock_state(state);
    st.config = config;
    st.state_seq = st.state_seq.wrapping_add(1);
    Ok((st.visible, st.version))
}

/// Apply a `set_theme` plugin effect using the standard user config path.
pub(super) fn apply_set_theme_effect(
    state: &Mutex<DaemonState>,
    name: Option<&str>,
    follow_system: bool,
) -> Result<(bool, u64), String> {
    let path = crate::paths::config_path();
    apply_set_theme_effect_at(state, &path, name, follow_system)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{DiscoveredPlugin, PluginManifest, PluginSource};

    fn temp_test_dir(prefix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn apply_set_theme_effect_at_writes_temp_config_and_bumps_state_seq() {
        let dir = temp_test_dir("neoscope-theme-effect-test");
        let cfg_path = dir.join("config.json");
        std::fs::write(&cfg_path, r#"{"followSystem": true}"#).unwrap();

        let state = Mutex::new(DaemonState::default());
        let seq_before = state.lock().unwrap().state_seq;

        apply_set_theme_effect_at(&state, &cfg_path, Some("lovi-sophia"), false).unwrap();

        let st = state.lock().unwrap();
        assert!(!st.config.follow_system);
        assert_eq!(st.config.active_colorscheme, "lovi-sophia");
        assert_eq!(st.state_seq, seq_before.wrapping_add(1));
        drop(st);

        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert_eq!(saved.get("followSystem"), Some(&json!(false)));
        assert_eq!(saved.get("activeColorscheme"), Some(&json!("lovi-sophia")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_cache_invokes_plugins_in_isolated_temp_dir() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_test_dir("neoscope-cmd-clear-cache");
        let log = dir.join("clear.log");
        let script = dir.join("plugin.py");
        let py = r#"#!/usr/bin/env python3
import sys, json
LOG = "__LOG__"
for line in sys.stdin:
    if not line.strip():
        continue
    req = json.loads(line)
    method, rid = req.get("method"), req.get("id")
    if method == "clear_cache":
        with open(LOG, "a") as f:
            f.write("cleared\n")
        result = {"cleared": True}
    else:
        result = {}
    sys.stdout.write(json.dumps({"id": rid, "result": result}) + "\n")
    sys.stdout.flush()
    if method == "shutdown":
        break
"#
        .replace("__LOG__", &log.to_string_lossy());
        std::fs::write(&script, py).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let state = Mutex::new(DaemonState {
            plugins: vec![DiscoveredPlugin {
                dir: dir.clone(),
                source: PluginSource::User,
                manifest: PluginManifest {
                    id: "cache-test".to_string(),
                    name: "cache-test".to_string(),
                    version: "1.0.0".to_string(),
                    enabled: true,
                    description: String::new(),
                    icon: String::new(),
                    search_bar_icon: String::new(),
                    show_when: "always".to_string(),
                    exec: Some(script.to_string_lossy().into_owned()),
                    command_prefixes: Vec::new(),
                    after: None,
                    raw: serde_json::Map::new(),
                },
            }],
            ..DaemonState::default()
        });

        let (resp, _, _) = handle_clear_cache_unlocked(&state);
        assert_eq!(resp.get("ok"), Some(&json!(true)), "{resp}");
        let cleared = resp.get("cleared").and_then(Value::as_array).unwrap();
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].get("plugin"), Some(&json!("cache-test")));
        assert_eq!(cleared[0].get("ok"), Some(&json!(true)));
        assert_eq!(std::fs::read_to_string(&log).unwrap().trim(), "cleared");

        state.lock().unwrap().stop_all_plugins();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
