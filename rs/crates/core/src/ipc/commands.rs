//! Registered daemon commands, dangerous-command confirmation, and cache clearing.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::DaemonState;
use crate::apps;
use crate::config::Config;
use crate::plugin_host;
use crate::plugins::DiscoveredPlugin;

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
            description: "Apply kapture default-dark preset + lovi-sophia theme".into(),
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
            description: "Apply kapture default-light preset + lovi-patricia theme".into(),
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

fn spawn_argv(argv: &[String]) -> Result<(), String> {
    let Some(bin) = argv.first() else {
        return Err("empty argv".to_string());
    };
    std::process::Command::new(bin)
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to spawn '{bin}': {e}"))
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

    pub(super) fn handle_command_msg(&mut self, msg: &Value) -> Value {
        let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() {
            return json!({"ok": false, "error": "missing command name"});
        }
        let Some(entry) = self.command_entry(name) else {
            return json!({"ok": false, "error": format!("unknown command: {name}")});
        };
        self.prune_armed_commands();
        if entry.dangerous {
            let token = msg
                .get("confirm_token")
                .and_then(Value::as_str)
                .unwrap_or("");
            let key = Self::canonical_command_key(&entry);
            let armed = self.armed_commands.remove(&key);
            let ok = armed.as_ref().is_some_and(|a| {
                a.expires_at > Instant::now() && !token.is_empty() && token == a.token
            });
            if !ok {
                return json!({"ok": false, "error": format!("dangerous command requires confirmation via /cmd: {name}")});
            }
        }
        match self.execute_command_action(&entry.action) {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(e) => json!({"ok": false, "error": e}),
        }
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

    pub(super) fn clear_caches(&mut self) -> Value {
        let mut cleared: Vec<Value> = Vec::new();
        let plugin_ids: Vec<String> = self
            .plugins
            .iter()
            .filter(|p| p.manifest.enabled && p.manifest.exec.is_some())
            .map(|p| p.manifest.id.clone())
            .collect();
        for plugin_id in plugin_ids {
            let Some(plugin) = self.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
                continue;
            };
            let Some(exec) = plugin.manifest.exec.clone() else {
                continue;
            };
            let plugin_dir = plugin.dir.clone();
            let options = plugin
                .manifest
                .raw
                .get("options")
                .cloned()
                .unwrap_or_else(|| Value::Object(Default::default()));
            let section = self
                .config
                .plugins
                .get(&plugin_id)
                .cloned()
                .unwrap_or_else(|| Value::Object(Default::default()));
            let mut proc =
                match self.take_plugin_proc(&plugin_id, &plugin_dir, &exec, &section, &options) {
                    Ok(p) => p,
                    Err(e) => {
                        cleared.push(json!({"plugin": plugin_id, "ok": false, "error": e}));
                        continue;
                    }
                };
            match proc.clear_cache(plugin_host::DEFAULT_TIMEOUT) {
                Ok(result) => {
                    let _ = self.finish_plugin_search_success(&plugin_id, proc);
                    cleared.push(json!({"plugin": plugin_id, "ok": true, "result": result}));
                }
                Err(e) => {
                    let unsupported = e.contains("unknown_method") || e.contains("unknown method");
                    if unsupported {
                        // Plugin has no clear_cache hook; process is healthy.
                        let _ = self.finish_plugin_search_success(&plugin_id, proc);
                        cleared.push(json!({"plugin": plugin_id, "ok": true, "supported": false}));
                    } else {
                        let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
                        self.record_plugin_search_failure(&plugin_id);
                        cleared.push(json!({"plugin": plugin_id, "ok": false, "error": e}));
                    }
                }
            }
        }
        self.apps = apps::load_desktop_apps();
        json!({"ok": true, "cleared": cleared, "apps": self.apps.len()})
    }

    fn execute_command_action(&mut self, action: &CommandAction) -> Result<Value, String> {
        match action {
            CommandAction::ClearCache => Ok(self.clear_caches()),
            CommandAction::Argv(argv) => {
                spawn_argv(argv)?;
                Ok(json!({"spawned": true, "argv": argv}))
            }
            CommandAction::SwitchTheme { argv, theme_name } => {
                spawn_argv(argv)?;
                // Persist matching theme name (mirrors commandline plugin).
                let path = crate::paths::config_path();
                let mut map = crate::config::load_user_map(&path)?;
                map.insert("followSystem".to_string(), Value::Bool(false));
                map.insert(
                    "activeColorscheme".to_string(),
                    Value::String(theme_name.clone()),
                );
                crate::config::save_user_map(&path, &map)?;
                // Refresh in-memory config so subsequent reads see it.
                self.config = Config::load();
                Ok(json!({"theme": theme_name, "spawned": true}))
            }
        }
    }
}
