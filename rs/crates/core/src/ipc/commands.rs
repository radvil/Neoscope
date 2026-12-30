//! Registered daemon commands, dangerous-command confirmation, and cache clearing.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{lock_state, DaemonState};
use crate::apps;
use crate::config::Config;
use crate::plugin_host;
use crate::plugins::{self, DiscoveredPlugin};

/// A registered command (reference: `api.register_command` / runtime).
#[derive(Debug, Clone)]
pub struct CommandEntry {
    /// Command id (unqualified).
    pub id: String,
    /// Owning plugin id.
    pub plugin: String,
    /// Human-readable description.
    pub description: String,
    /// Whether two-press confirmation is required.
    pub dangerous: bool,
    /// Execution strategy.
    pub action: CommandAction,
}

/// How a registered command executes.
#[derive(Debug, Clone)]
pub enum CommandAction {
    /// Spawn a process directly without shell interpolation.
    Argv(Vec<String>),
    /// Clear plugin caches and rebuild desktop app index.
    ClearCache,
    /// Run theme switch command and persist matching config.
    SwitchTheme {
        /// Command argv to spawn.
        argv: Vec<String>,
        /// Colorscheme name to save in user config.
        theme_name: String,
    },
}

/// Short-lived confirmation token for a dangerous command.
#[derive(Debug, Clone)]
pub(super) struct ArmedCommand {
    pub(super) expires_at: Instant,
    pub(super) token: String,
}

fn builtin_command_entries() -> Vec<CommandEntry> {
    vec![
        CommandEntry {
            id: "reboot".into(),
            plugin: "commandline".into(),
            description: "Restart the system".into(),
            dangerous: true,
            action: CommandAction::Argv(vec!["systemctl".into(), "reboot".into()]),
        },
        CommandEntry {
            id: "poweroff".into(),
            plugin: "commandline".into(),
            description: "Shut down the system".into(),
            dangerous: true,
            action: CommandAction::Argv(vec!["systemctl".into(), "poweroff".into()]),
        },
        CommandEntry {
            id: "lockscreen".into(),
            plugin: "commandline".into(),
            description: "Lock the current session".into(),
            dangerous: true,
            action: CommandAction::Argv(vec!["loginctl".into(), "lock-session".into()]),
        },
        CommandEntry {
            id: "clear-cache".into(),
            plugin: "commandline".into(),
            description: "Clear plugin caches and rebuild app index".into(),
            dangerous: false,
            action: CommandAction::ClearCache,
        },
        CommandEntry {
            id: "switch-dark-mode".into(),
            plugin: "commandline".into(),
            description: "Apply kapture default-dark preset (+ lovi-sophia theme when not following system)".into(),
            dangerous: false,
            action: CommandAction::SwitchTheme {
                argv: vec![
                    "kapture".into(),
                    "apply".into(),
                    "default-dark".into(),
                    "--theme=light".into(),
                    "--no-overlay".into(),
                    "--skip=wallpaper,window-rules,panel-layout".into(),
                    "--yes".into(),
                ],
                theme_name: "lovi-sophia".into(),
            },
        },
        CommandEntry {
            id: "switch-light-mode".into(),
            plugin: "commandline".into(),
            description: "Apply kapture default-light preset (+ lovi-patricia theme when not following system)".into(),
            dangerous: false,
            action: CommandAction::SwitchTheme {
                argv: vec![
                    "kapture".into(),
                    "apply".into(),
                    "default-light".into(),
                    "--theme=dark".into(),
                    "--no-overlay".into(),
                    "--skip=wallpaper,window-rules,panel-layout".into(),
                    "--yes".into(),
                ],
                theme_name: "lovi-patricia".into(),
            },
        },
    ]
}

pub(super) fn build_command_registry(
    plugins: &[DiscoveredPlugin],
) -> HashMap<String, CommandEntry> {
    let mut commands: HashMap<String, CommandEntry> = HashMap::new();
    let mut register = |entry: CommandEntry| {
        let qualified = format!("{}:{}", entry.plugin, entry.id);
        commands.insert(qualified, entry.clone());
        // Unqualified name only if not taken (reference: setdefault).
        commands.entry(entry.id.clone()).or_insert(entry);
    };

    for entry in builtin_command_entries() {
        register(entry);
    }

    // Manifest-declared commands (defensive, reference-compatible shape).
    for plugin in plugins {
        let Some(declared) = plugin
            .manifest
            .raw
            .get("commands")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for item in declared {
            let Some(id) = item.get("id").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let dangerous = item
                .get("dangerous")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let action = if let Some(argv) = item.get("argv").and_then(Value::as_array) {
                let argv: Vec<String> = argv
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                if argv.is_empty() {
                    continue;
                }
                CommandAction::Argv(argv)
            } else if id == "clear-cache" {
                CommandAction::ClearCache
            } else {
                // No safe generic handler declared; skip.
                continue;
            };
            register(CommandEntry {
                id: id.to_string(),
                plugin: plugin.manifest.id.clone(),
                description,
                dangerous,
                action,
            });
        }
    }
    commands
}

fn new_confirm_token() -> String {
    use std::io::Read;
    let mut buf = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    } else {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((now.as_nanos() >> (i * 5)) ^ ((std::process::id() as u128) << (i % 7))) as u8;
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Abstraction for executing external command `argv` so tests can substitute
/// a harmless recorder without ever spawning real system/power commands.
pub(super) trait CommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String>;
}

struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, argv: &[String]) -> Result<(), String> {
        spawn_argv(argv)
    }
}

fn spawn_argv(argv: &[String]) -> Result<(), String> {
    let Some(bin) = argv.first() else {
        return Err("empty argv".to_string());
    };
    let child = std::process::Command::new(bin)
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn '{bin}': {e}"))?;
    // Reap in the background (shared with app launches) instead of
    // dropping the handle and leaving a zombie behind (T7).
    apps::reap_child(child);
    Ok(())
}

impl DaemonState {
    fn prune_armed_commands(&mut self) {
        let now = Instant::now();
        self.armed_commands.retain(|_, a| a.expires_at > now);
    }

    fn canonical_command_key(entry: &CommandEntry) -> String {
        format!("{}:{}", entry.plugin, entry.id)
    }

    pub(super) fn rebuild_commands(&mut self) {
        self.commands = build_command_registry(&self.plugins);
    }

    pub(super) fn command_entry(&self, name: &str) -> Option<CommandEntry> {
        self.commands.get(name).cloned()
    }

    pub(super) fn command_list_values(&self) -> Vec<Value> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut list: Vec<Value> = Vec::new();
        let mut entries: Vec<&CommandEntry> = self.commands.values().collect();
        entries.sort_by(|a, b| a.plugin.cmp(&b.plugin).then(a.id.cmp(&b.id)));
        for c in entries {
            let key = format!("{}:{}", c.plugin, c.id);
            if !seen.insert(key) {
                continue;
            }
            list.push(json!({
                "id": c.id,
                "plugin": c.plugin,
                "description": c.description,
                "dangerous": c.dangerous,
            }));
        }
        list
    }

    pub(super) fn list_commands_response(&self) -> Value {
        json!({"ok": true, "commands": self.command_list_values()})
    }

    pub(super) fn handle_arm_command_msg(&mut self, msg: &Value) -> Value {
        let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() {
            return json!({"ok": false, "error": "missing command name"});
        }
        let Some(entry) = self.command_entry(name) else {
            return json!({"ok": false, "error": format!("unknown command: {name}")});
        };
        if !entry.dangerous {
            return json!({"ok": true, "token": ""});
        }
        self.prune_armed_commands();
        let token = new_confirm_token();
        let key = Self::canonical_command_key(&entry);
        self.armed_commands.insert(
            key,
            ArmedCommand {
                expires_at: Instant::now() + Duration::from_secs(15),
                token: token.clone(),
            },
        );
        json!({"ok": true, "token": token})
    }
}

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
    st.rebuild_commands();
    st.armed_commands.clear();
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

/// Persist `activeColorscheme = name` (`followSystem = false`) in `config_path`,
/// reload `DaemonState::config`, bump `state_seq`, and return `(visible, version)`.
pub(super) fn apply_set_theme_effect_at(
    state: &Mutex<DaemonState>,
    config_path: &std::path::Path,
    name: &str,
) -> Result<(bool, u64), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("set_theme effect requires a non-empty name".to_string());
    }
    let mut map = crate::config::load_user_map(config_path)?;
    map.insert("followSystem".to_string(), Value::Bool(false));
    map.insert(
        "activeColorscheme".to_string(),
        Value::String(trimmed.to_string()),
    );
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
    name: &str,
) -> Result<(bool, u64), String> {
    let path = crate::paths::config_path();
    apply_set_theme_effect_at(state, &path, name)
}

pub(super) fn handle_command_unlocked(
    state: &Mutex<DaemonState>,
    msg: &Value,
) -> (Value, bool, u64) {
    let config_path = crate::paths::config_path();
    handle_command_unlocked_with_runner(state, msg, &SystemCommandRunner, &config_path)
}

pub(super) fn handle_command_unlocked_with_runner(
    state: &Mutex<DaemonState>,
    msg: &Value,
    runner: &dyn CommandRunner,
    config_path: &std::path::Path,
) -> (Value, bool, u64) {
    let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
    if name.is_empty() {
        let (visible, version) = {
            let st = lock_state(state);
            (st.visible, st.version)
        };
        return (
            json!({"ok": false, "error": "missing command name"}),
            visible,
            version,
        );
    }
    let entry = {
        let mut st = lock_state(state);
        let Some(entry) = st.command_entry(name) else {
            return (
                json!({"ok": false, "error": format!("unknown command: {name}")}),
                st.visible,
                st.version,
            );
        };
        st.prune_armed_commands();
        if entry.dangerous {
            let token = msg
                .get("confirm_token")
                .and_then(Value::as_str)
                .unwrap_or("");
            let key = DaemonState::canonical_command_key(&entry);
            let armed = st.armed_commands.remove(&key);
            let ok = armed.as_ref().is_some_and(|a| {
                a.expires_at > Instant::now() && !token.is_empty() && token == a.token
            });
            if !ok {
                return (
                    json!({"ok": false, "error": format!("dangerous command requires confirmation via /cmd: {name}")}),
                    st.visible,
                    st.version,
                );
            }
        }
        entry
    };
    let resp = match &entry.action {
        CommandAction::ClearCache => handle_clear_cache_unlocked(state).0,
        CommandAction::Argv(argv) => match runner.run(argv) {
            Ok(()) => json!({"ok": true, "result": {"spawned": true, "argv": argv}}),
            Err(e) => json!({"ok": false, "error": e}),
        },
        CommandAction::SwitchTheme { argv, theme_name } => {
            let result = (|| -> Result<Value, String> {
                runner.run(argv)?;
                let mut map = crate::config::load_user_map(config_path)?;
                let follow_system = Config::load_from(config_path).follow_system;
                if !follow_system {
                    map.insert("followSystem".to_string(), Value::Bool(false));
                    map.insert(
                        "activeColorscheme".to_string(),
                        Value::String(theme_name.clone()),
                    );
                    crate::config::save_user_map(config_path, &map)?;
                    Ok(json!({"theme": theme_name, "spawned": true}))
                } else {
                    Ok(json!({"theme": Value::Null, "spawned": true, "followSystem": true}))
                }
            })();
            // Refresh cached config outside the lock acquisition.
            let config = Config::load_from(config_path);
            let apps = apps::load_desktop_apps();
            let mut st = lock_state(state);
            st.config = config;
            st.apps = apps;
            match result {
                Ok(r) => json!({"ok": true, "result": r}),
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
    };
    let st = lock_state(state);
    (resp, st.visible, st.version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn zombie_children_of_self() -> usize {
        let me = std::process::id().to_string();
        let mut count = 0;
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return 0;
        };
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_none_or(|n| !n.chars().all(|c| c.is_ascii_digit()))
            {
                continue;
            }
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some((_, rest)) = stat.rsplit_once(')') else {
                continue;
            };
            let mut fields = rest.split_whitespace();
            let state = fields.next();
            let ppid = fields.next();
            if state == Some("Z") && ppid == Some(me.as_str()) {
                count += 1;
            }
        }
        count
    }

    /// T7: a spawned `/cmd` child that exits must be reaped (no zombie
    /// left behind for the daemon to accumulate). Uses `/bin/true` only.
    #[test]
    fn spawned_command_children_are_reaped() {
        spawn_argv(&["/bin/true".to_string()]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if zombie_children_of_self() == 0 {
                // Sustained-zero check: gives the child time to exit and
                // the reaper (100 ms poll) time to collect it.
                std::thread::sleep(Duration::from_millis(300));
                assert_eq!(
                    zombie_children_of_self(),
                    0,
                    "spawned command left a zombie child"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "spawned command child was never reaped"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    fn apply_set_theme_effect_at_writes_temp_config_and_bumps_state_seq() {
        let dir = std::env::temp_dir().join(format!(
            "neoscope-theme-effect-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        std::fs::write(&cfg_path, r#"{"followSystem": true}"#).unwrap();

        let state = Mutex::new(DaemonState::default());
        let seq_before = state.lock().unwrap().state_seq;

        apply_set_theme_effect_at(&state, &cfg_path, "lovi-sophia").unwrap();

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
    fn command_listing_includes_builtin_and_manifest_commands() {
        let mut st = DaemonState::default();
        st.rebuild_commands();
        let resp = st.list_commands_response();
        assert_eq!(resp.get("ok"), Some(&json!(true)));
        let cmds = resp.get("commands").and_then(Value::as_array).unwrap();
        let ids: Vec<&str> = cmds
            .iter()
            .filter_map(|c| c.get("id").and_then(Value::as_str))
            .collect();
        assert!(ids.contains(&"reboot"));
        assert!(ids.contains(&"poweroff"));
        assert!(ids.contains(&"lockscreen"));
        assert!(ids.contains(&"clear-cache"));
        assert!(ids.contains(&"switch-dark-mode"));
        assert!(ids.contains(&"switch-light-mode"));
    }

    #[test]
    fn dangerous_command_refused_without_token_and_records_nothing() {
        let dir = temp_test_dir("neoscope-cmd-refuse");
        let cfg_path = dir.join("config.json");
        let state = Mutex::new(DaemonState::default());
        state.lock().unwrap().rebuild_commands();
        let runner = RecordingCommandRunner::default();

        // Missing token must be refused.
        let (resp, _, _) = handle_command_unlocked_with_runner(
            &state,
            &json!({"cmd": "command", "name": "reboot"}),
            &runner,
            &cfg_path,
        );
        assert_eq!(resp.get("ok"), Some(&json!(false)), "{resp}");
        assert!(runner.recorded().is_empty());

        // Wrong token must also be refused.
        let arm = state
            .lock()
            .unwrap()
            .handle_arm_command_msg(&json!({"name": "reboot"}));
        assert_eq!(arm.get("ok"), Some(&json!(true)), "{arm}");
        let (resp2, _, _) = handle_command_unlocked_with_runner(
            &state,
            &json!({"cmd": "command", "name": "reboot", "confirm_token": "wrong-token"}),
            &runner,
            &cfg_path,
        );
        assert_eq!(resp2.get("ok"), Some(&json!(false)), "{resp2}");
        assert!(runner.recorded().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dangerous_command_armed_and_confirmed_records_argv_without_spawning() {
        let dir = temp_test_dir("neoscope-cmd-confirm");
        let cfg_path = dir.join("config.json");
        let state = Mutex::new(DaemonState::default());
        state.lock().unwrap().rebuild_commands();
        let runner = RecordingCommandRunner::default();

        let arm = state
            .lock()
            .unwrap()
            .handle_arm_command_msg(&json!({"name": "reboot"}));
        let token = arm.get("token").and_then(Value::as_str).unwrap().to_string();
        assert!(!token.is_empty());

        let (resp, _, _) = handle_command_unlocked_with_runner(
            &state,
            &json!({"cmd": "command", "name": "reboot", "confirm_token": token}),
            &runner,
            &cfg_path,
        );
        assert_eq!(resp.get("ok"), Some(&json!(true)), "{resp}");
        assert_eq!(
            runner.recorded(),
            vec![vec!["systemctl".to_string(), "reboot".to_string()]]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switch_theme_command_uses_recorder_and_temp_config() {
        let dir = temp_test_dir("neoscope-cmd-theme");
        let cfg_path = dir.join("config.json");
        std::fs::write(&cfg_path, r#"{"followSystem": false}"#).unwrap();

        let state = Mutex::new(DaemonState::default());
        state.lock().unwrap().rebuild_commands();
        let runner = RecordingCommandRunner::default();

        let (resp, _, _) = handle_command_unlocked_with_runner(
            &state,
            &json!({"cmd": "command", "name": "switch-dark-mode"}),
            &runner,
            &cfg_path,
        );
        assert_eq!(resp.get("ok"), Some(&json!(true)), "{resp}");
        assert_eq!(runner.recorded().len(), 1);
        assert_eq!(runner.recorded()[0][0], "kapture");

        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert_eq!(saved.get("activeColorscheme"), Some(&json!("lovi-sophia")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_cache_invokes_plugins_in_isolated_temp_dir() {
        use crate::plugins::{PluginManifest, PluginSource};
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
