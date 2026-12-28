//! Minimal Unix-socket JSON IPC for the Rust rewrite.
//!
//! Protocol matches Audit: request `{"cmd":"...","args":...}` / response
//! `{"ok":true/false,...}` as JSON line. Socket is separate from the live
//! Python daemon (`neoscope-rs.sock`).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

use crate::apps::{self, DesktopEntry};
use crate::config::Config;
use crate::plugin_host::{self, PluginProcess};
use crate::plugins::{self, DiscoveredPlugin};

const MAX_IPC_REQUEST_BYTES: usize = 1024 * 1024;

fn read_line_bounded<R: BufRead>(reader: &mut R, max_bytes: usize) -> std::io::Result<String> {
    let mut buf = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            break;
        }
        let (take, found_newline) = match available.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (available.len(), false),
        };
        if buf.len() + take > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "line too long",
            ));
        }
        buf.extend_from_slice(&available[..take]);
        reader.consume(take);
        if found_newline {
            break;
        }
    }
    String::from_utf8(buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Send one IPC request and return parsed response.
pub fn send_request(socket: &Path, msg: &Value) -> Result<Value, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot connect to {}: {e}", socket.display()))?;
    let line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("write failed: {e}"))?;
    let mut reader = BufReader::new(stream);
    let resp_line = read_line_bounded(&mut reader, MAX_IPC_REQUEST_BYTES)
        .map_err(|e| format!("read failed: {e}"))?;
    if resp_line.trim().is_empty() {
        return Err("empty response".to_string());
    }
    serde_json::from_str(resp_line.trim()).map_err(|e| format!("invalid response: {e}"))
}

/// Max consecutive spawn/init/search failures for one plugin before the
/// daemon stops (re)spawning it. Reset by a successful search or `reload`.
pub const MAX_PLUGIN_RESTARTS: u32 = 3;

/// How long a client connection may take to send its request line before
/// the connection is dropped (BUG-02). Normal clients write immediately
/// after connecting, so this only reaps silent/stalled connections.
pub const IPC_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Persistent per-plugin session: the reused process (if any) plus its
/// consecutive-failure count toward `MAX_PLUGIN_RESTARTS`.
#[derive(Default)]
pub struct PluginSession {
    /// Reused plugin process, if currently spawned and not yet evicted.
    pub proc: Option<PluginProcess>,
    /// Consecutive failures since the last successful search.
    pub consecutive_failures: u32,
}

/// A registered command (reference: api.register_command / runtime).
#[derive(Debug, Clone)]
pub struct CommandEntry {
    /// Command id (unqualified).
    pub id: String,
    /// Owning plugin id.
    pub plugin: String,
    /// Human description.
    pub description: String,
    /// Whether the command requires arm/confirm before execution.
    pub dangerous: bool,
    /// Daemon-side execution action.
    pub action: CommandAction,
}

/// How a built-in command is executed by the daemon.
#[derive(Debug, Clone)]
pub enum CommandAction {
    /// Spawn an allowlisted argv (fire-and-forget, detached).
    Argv(Vec<String>),
    /// Clear plugin/app caches (rebuild app index).
    ClearCache,
    /// Run a kapture theme switch argv, then persist the matching theme name.
    SwitchTheme {
        /// Argv to spawn (e.g. kapture apply ...).
        argv: Vec<String>,
        /// Theme name persisted to config after a successful spawn.
        theme_name: String,
    },
}

#[derive(Debug, Clone)]
struct ArmedCommand {
    expires_at: std::time::Instant,
    token: String,
}

/// Minimal daemon state (no UI).
#[derive(Default)]
pub struct DaemonState {
    /// Whether overlay is logically visible.
    pub visible: bool,
    /// Last injected seed/query.
    pub last_seed: String,
    /// Buffered typed text (no UI flush target yet).
    pub buffer: String,
    /// Whether Return was buffered (submit intent).
    pub submit_pending: bool,
    /// Deadline at which buffered input auto-flushes (`bufferTimeoutMs`
    /// after the last `buffer_key`), if armed.
    pub buffer_deadline: Option<std::time::Instant>,
    /// Flushed `(text, submit)` awaiting delivery to the GUI via the next
    /// `state` poll (consume-on-read), mirroring Python `queryInjected`.
    pub pending_injection: Option<(String, bool)>,
    /// Buffer version counter.
    pub version: u64,
    /// Buffer file path (rs runtime path).
    pub buffer_path: std::path::PathBuf,
    /// Indexed desktop apps.
    pub apps: Vec<DesktopEntry>,
    /// Loaded config.
    pub config: Config,
    /// Discovered plugins.
    pub plugins: Vec<DiscoveredPlugin>,
    /// Persistent (reused) plugin sessions, keyed by plugin id.
    pub plugin_sessions: HashMap<String, PluginSession>,
    /// Incremented on `reload` so in-flight searches don't re-insert stale processes.
    reload_generation: u64,
    /// Registered commands (qualified + unqualified names) for IPC/CLI.
    pub commands: HashMap<String, CommandEntry>,
    /// Armed dangerous-command confirmations: name -> (expiry, token).
    armed_commands: HashMap<String, ArmedCommand>,
}

impl std::fmt::Debug for DaemonState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonState")
            .field("visible", &self.visible)
            .field("last_seed", &self.last_seed)
            .field("buffer", &self.buffer)
            .field("submit_pending", &self.submit_pending)
            .field("version", &self.version)
            .field("buffer_path", &self.buffer_path)
            .field("apps", &self.apps)
            .field("config", &self.config)
            .field("plugins", &self.plugins)
            .finish_non_exhaustive()
    }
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

fn build_command_registry(plugins: &[DiscoveredPlugin]) -> HashMap<String, CommandEntry> {
    let mut commands: HashMap<String, CommandEntry> = HashMap::new();
    let mut register = |entry: CommandEntry| {
        let qualified = format!("{}:{}", entry.plugin, entry.id);
        commands.insert(qualified, entry.clone());
        // unqualified name only if not taken (reference: setdefault)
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
                    .map(|s| s.to_string())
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
        .map_err(|e| format!("failed to spawn '{}': {e}", bin))
}

impl DaemonState {
    /// Handle one IPC command.
    pub fn handle(&mut self, msg: &Value) -> Value {
        self.flush_if_expired();
        let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
        match cmd {
            "ping" => json!({"ok": true, "name": crate::PROGRAM_NAME, "visible": self.visible}),
            "open" => {
                let seed = msg
                    .get("seed")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.visible = true;
                if !seed.is_empty() {
                    self.last_seed = seed;
                }
                json!({"ok": true, "visible": self.visible})
            }
            "toggle" => {
                if self.visible {
                    self.visible = false;
                    self.last_seed.clear();
                    self.clear_buffer_state();
                } else {
                    let seed = msg
                        .get("seed")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    self.visible = true;
                    if !seed.is_empty() {
                        self.last_seed = seed;
                    }
                }
                json!({"ok": true, "visible": self.visible})
            }
            "hide" => {
                self.visible = false;
                self.last_seed.clear();
                self.clear_buffer_state();
                json!({"ok": true, "visible": self.visible})
            }
            "buffer_key" => {
                let key = msg.get("key").and_then(Value::as_str).unwrap_or("");
                if !self.visible {
                    self.visible = true;
                }
                self.apply_buffered_key(key);
                // (Re)arm the auto-flush deadline from config (BUG-01),
                // mirroring Python's single-shot buffer timer. Escape
                // hides and clears the deadline, so arm only when visible.
                if self.visible {
                    let timeout_ms = self.config.buffer_timeout_ms.max(0) as u64;
                    self.buffer_deadline = Some(
                        std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms),
                    );
                }
                json!({"ok": true, "version": self.version, "buffer": self.buffer, "visible": self.visible})
            }
            "flush" => {
                // Deliver buffered text+submit to the GUI via the next
                // `state` poll instead of silently discarding (BUG-13).
                self.flush_buffer_to_pending();
                json!({"ok": true, "version": self.version, "buffer": self.buffer})
            }
            "search" => {
                let timing_start = std::time::Instant::now();
                let query = msg.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = msg
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize)
                    .unwrap_or(self.config.max_results as usize);
                let command_mode = query.trim_start().starts_with('/');
                let mut results: Vec<Value> = if command_mode {
                    Vec::new()
                } else {
                    apps::search_apps(&self.apps, query, limit)
                        .into_iter()
                        .map(|app| {
                            json!({
                                "kind": "app",
                                "plugin": "",
                                "title": app.name,
                                "subtitle": app.exec,
                                "icon": app.icon,
                                "searchBarIcon": "",
                                "uiSlot": "",
                                "payload": {"exec": app.exec, "terminal": app.terminal}
                            })
                        })
                        .collect()
                };

                if query.trim().is_empty() {
                    crate::timing::log_line(format!(
                        "daemon search empty total={:.2}ms results={}",
                        timing_start.elapsed().as_secs_f64() * 1000.0,
                        results.len()
                    ));
                    return json!({"ok": true, "results": results});
                }

                // Opt-in progressive mode (P0-4c): return app results
                // immediately without running plugins. Default/absent
                // keeps the full search below (backward compatible).
                if msg.get("appsOnly").and_then(Value::as_bool) == Some(true) {
                    crate::timing::log_line(format!(
                        "daemon search apps-only total={:.2}ms results={}",
                        timing_start.elapsed().as_secs_f64() * 1000.0,
                        results.len()
                    ));
                    return json!({"ok": true, "results": results});
                }
                let plugins_start = std::time::Instant::now();

                let app_count = results.len();
                let plugin_order: Vec<usize> = if command_mode {
                    (0..self.plugins.len()).collect()
                } else {
                    crate::plugins::order_for_normal_search(&self.plugins)
                };
                // Phase 1 (under lock): take each eligible plugin's
                // persistent process out of its session. Prepare failures
                // are recorded in their plugin-order slot.
                enum Slot {
                    Failed(String, String),
                    Ready(usize),
                }
                let mut jobs: Vec<(String, PluginProcess, Value, Value)> = Vec::new();
                let mut slots: Vec<Slot> = Vec::new();
                for idx in plugin_order {
                    // Clone what we need so `self` can be borrowed mutably
                    // for the persistent plugin process below.
                    let (plugin_id, plugin_dir, exec, options) = {
                        let plugin = &self.plugins[idx];
                        if command_mode {
                            // Slash-command mode: only plugins declaring slash command prefixes.
                            if plugin.manifest.command_prefixes.is_empty() {
                                continue;
                            }
                        }
                        if plugin.manifest.show_when == "no_results" && app_count > 0 {
                            continue;
                        }
                        let Some(exec) = plugin.manifest.exec.clone() else {
                            continue;
                        };
                        let options = plugin
                            .manifest
                            .raw
                            .get("options")
                            .cloned()
                            .unwrap_or_else(|| Value::Object(Default::default()));
                        (
                            plugin.manifest.id.clone(),
                            plugin.dir.clone(),
                            exec,
                            options,
                        )
                    };
                    let section = self
                        .config
                        .plugins
                        .get(&plugin_id)
                        .cloned()
                        .unwrap_or_else(|| Value::Object(Default::default()));
                    match self.take_plugin_proc(&plugin_id, &plugin_dir, &exec, &section, &options)
                    {
                        Ok(proc) => {
                            slots.push(Slot::Ready(jobs.len()));
                            jobs.push((plugin_id, proc, section, options));
                        }
                        Err(e) => slots.push(Slot::Failed(plugin_id, e)),
                    }
                }
                let job_ids: Vec<String> = jobs.iter().map(|job| job.0.clone()).collect();

                // Phase 2: run plugin searches concurrently, one scoped
                // thread per plugin. Each thread owns its plugin process
                // for the duration and returns it with the result.
                let mut outcomes: Vec<Option<(PluginProcess, Result<Value, String>)>> =
                    (0..jobs.len()).map(|_| None).collect();
                std::thread::scope(|scope| {
                    let mut handles = Vec::with_capacity(jobs.len());
                    for (_job_id, mut proc, section, options) in jobs.into_iter() {
                        handles.push(scope.spawn(move || {
                            let result = proc.search(
                                query,
                                section,
                                options,
                                Value::Array(vec![]),
                                plugin_host::DEFAULT_TIMEOUT,
                            );
                            (proc, result)
                        }));
                    }
                    for (job_idx, handle) in handles.into_iter().enumerate() {
                        // A panicked worker loses its process (dropped/
                        // killed on unwind); its slot stays `None` and is
                        // counted as that plugin's failure below.
                        if let Ok(outcome) = handle.join() {
                            outcomes[job_idx] = Some(outcome);
                        }
                    }
                });

                // Phase 3: reassemble in configured plugin order,
                // regardless of completion order, after the app results.
                let mut failed_procs: Vec<PluginProcess> = Vec::new();
                for slot in slots {
                    match slot {
                        Slot::Failed(plugin_id, e) => {
                            eprintln!("warning: plugin {} search failed: {e}", plugin_id)
                        }
                        Slot::Ready(job_idx) => {
                            let plugin_id = &job_ids[job_idx];
                            match outcomes[job_idx].take() {
                                Some((proc, Ok(result))) => {
                                    let items = result
                                        .get("items")
                                        .and_then(Value::as_array)
                                        .cloned()
                                        .unwrap_or_default();
                                    self.finish_plugin_search_success(plugin_id, proc);
                                    results.extend(items);
                                }
                                Some((proc, Err(e))) => {
                                    eprintln!("warning: plugin {} search failed: {e}", plugin_id);
                                    self.record_plugin_search_failure(plugin_id);
                                    failed_procs.push(proc);
                                }
                                None => {
                                    eprintln!(
                                        "warning: plugin {} search failed: worker thread panicked",
                                        plugin_id
                                    );
                                    self.record_plugin_search_failure(plugin_id);
                                }
                            }
                        }
                    }
                }
                // Evicted hung/unusable processes are shut down (best
                // effort; killed by `shutdown`/`Drop`), never reused.
                for mut proc in failed_procs {
                    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
                }
                crate::timing::log_line(format!(
                    "daemon search full total={:.2}ms plugins={:.2}ms results={} command_mode={}",
                    timing_start.elapsed().as_secs_f64() * 1000.0,
                    plugins_start.elapsed().as_secs_f64() * 1000.0,
                    results.len(),
                    command_mode
                ));
                json!({"ok": true, "results": results})
            }
            "launch" => {
                let exec = msg.get("exec").and_then(Value::as_str).unwrap_or("");
                let terminal = msg
                    .get("terminal")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if exec.trim().is_empty() {
                    return json!({"ok": false, "error": "missing exec"});
                }
                let tokens = shell_split_like(exec);
                if tokens.is_empty() {
                    return json!({"ok": false, "error": "empty exec"});
                }
                let entry = DesktopEntry {
                    id: String::new(),
                    name: String::new(),
                    exec: exec.to_string(),
                    exec_tokens: tokens,
                    icon: String::new(),
                    terminal,
                };
                match apps::launch_entry(&entry) {
                    Ok(pid) => json!({"ok": true, "pid": pid}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "activate" => {
                let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
                let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));
                let secondary = msg
                    .get("secondary")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if plugin_id.trim().is_empty() {
                    return json!({"ok": false, "error": "missing plugin"});
                }
                let Some(plugin) = self.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
                    return json!({"ok": false, "error": format!("unknown plugin: {plugin_id}")});
                };
                let Some(exec) = plugin.manifest.exec.as_deref() else {
                    return json!({"ok": false, "error": format!("plugin '{}' has no exec", plugin.manifest.id)});
                };
                let section = self
                    .config
                    .plugins
                    .get(&plugin.manifest.id)
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                let options = plugin
                    .manifest
                    .raw
                    .get("options")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                match plugin_activate(&plugin.dir, exec, payload, secondary, section, options) {
                    Ok(result) => json!({"ok": true, "result": result}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "action" => {
                let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
                let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
                let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));
                if plugin_id.trim().is_empty() {
                    return json!({"ok": false, "error": "missing plugin"});
                }
                if action.trim().is_empty() {
                    return json!({"ok": false, "error": "missing action"});
                }
                let Some(plugin) = self.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
                    return json!({"ok": false, "error": format!("unknown plugin: {plugin_id}")});
                };
                let Some(exec) = plugin.manifest.exec.as_deref() else {
                    return json!({"ok": false, "error": format!("plugin '{}' has no exec", plugin.manifest.id)});
                };
                let section = self
                    .config
                    .plugins
                    .get(&plugin.manifest.id)
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                let options = plugin
                    .manifest
                    .raw
                    .get("options")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                match plugin_action(&plugin.dir, exec, action, payload, section, options) {
                    Ok(result) => {
                        let handled = result
                            .get("handled")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        json!({"ok": true, "handled": handled, "result": result})
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "reload_config" | "reload" => {
                self.reload_generation = self.reload_generation.wrapping_add(1);
                self.stop_all_plugins();
                self.config = Config::load();
                self.apps = apps::load_desktop_apps();
                self.plugins = plugins::discover_plugins(&self.config);
                self.rebuild_commands();
                self.armed_commands.clear();
                json!({"ok": true, "reloaded": true, "apps": self.apps.len(), "plugins": self.plugins.len()})
            }
            "clear_cache" => self.clear_caches(),
            "state" => {
                // Consume-on-read: a flushed injection is reported once.
                let (injected_text, injected_submit, has_injection) =
                    match self.pending_injection.take() {
                        Some((text, submit)) => (text, submit, true),
                        None => (String::new(), false, false),
                    };
                json!({"ok": true, "visible": self.visible, "seed": self.last_seed, "version": self.version, "buffer": self.buffer, "submitPending": self.submit_pending, "hasInjection": has_injection, "injectedText": injected_text, "injectedSubmit": injected_submit})
            }
            "commands" => {
                // Return unique registered commands (dedupe qualified/unqualified aliases).
                let mut seen: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                let mut list: Vec<Value> = Vec::new();
                // Stable-ish: sort by plugin then id.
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
                json!({"ok": true, "commands": list})
            }
            "command" => {
                let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
                if name.is_empty() {
                    return json!({"ok": false, "error": "missing command name"});
                }
                let Some(entry) = self.command_entry(name) else {
                    return json!({"ok": false, "error": format!("unknown command: {name}")});
                };
                if entry.dangerous {
                    let token = msg
                        .get("confirm_token")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let armed = self.armed_commands.get(name).cloned();
                    let ok = armed
                        .as_ref()
                        .map(|a| {
                            a.expires_at > std::time::Instant::now()
                                && !token.is_empty()
                                && token == a.token
                        })
                        .unwrap_or(false);
                    if !ok {
                        self.armed_commands.remove(name);
                        return json!({"ok": false, "error": format!("dangerous command requires confirmation via /cmd: {name}")});
                    }
                    self.armed_commands.remove(name);
                }
                match self.execute_command_action(&entry.action) {
                    Ok(result) => json!({"ok": true, "result": result}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "arm_command" => {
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
                let token = new_confirm_token();
                self.armed_commands.insert(
                    name.to_string(),
                    ArmedCommand {
                        expires_at: std::time::Instant::now() + std::time::Duration::from_secs(15),
                        token: token.clone(),
                    },
                );
                json!({"ok": true, "token": token})
            }
            _ => json!({"ok": false, "error": format!("unknown cmd: {cmd}")}),
        }
    }

    /// Stop (best effort) and forget all persistent plugin sessions,
    /// including their restart budgets. Used on `reload` and daemon exit.
    pub fn stop_all_plugins(&mut self) {
        for (_, mut session) in self.plugin_sessions.drain() {
            if let Some(mut proc) = session.proc.take() {
                let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            }
        }
    }

    /// Take the persistent process for `plugin_id` out of its session for
    /// use by one search, spawning+initializing it only when absent or no
    /// longer running. The caller owns the process during the search and
    /// must return it via `finish_plugin_search_success` or dispose of it
    /// via `record_plugin_search_failure` + shutdown, so a plugin process
    /// is never driven concurrently.
    ///
    /// Bounded restart (P0-2b): a crashed/dead-before-use process or a
    /// spawn/init failure counts one consecutive failure. At
    /// `MAX_PLUGIN_RESTARTS` consecutive failures this returns an error
    /// without spawning, until `reload` clears the session.
    fn take_plugin_proc(
        &mut self,
        plugin_id: &str,
        plugin_dir: &Path,
        exec: &str,
        section: &Value,
        options: &Value,
    ) -> Result<PluginProcess, String> {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();

        // Crashed/exited while idle: evict (dropped/reaped), count it.
        if let Some(proc) = session.proc.as_mut() {
            if !proc.is_running() {
                session.proc = None;
                session.consecutive_failures = session.consecutive_failures.saturating_add(1);
            }
        }

        if let Some(proc) = session.proc.take() {
            return Ok(proc);
        }
        if session.consecutive_failures >= MAX_PLUGIN_RESTARTS {
            return Err(format!(
                "plugin {plugin_id} restart limit exceeded after {} consecutive failures",
                session.consecutive_failures
            ));
        }
        let mut proc = match PluginProcess::spawn(plugin_dir, exec) {
            Ok(proc) => proc,
            Err(e) => {
                session.consecutive_failures = session.consecutive_failures.saturating_add(1);
                return Err(e);
            }
        };
        // On init failure `proc` is dropped (killed) and not stored.
        if let Err(e) = proc.init(
            plugin_dir,
            section.clone(),
            options.clone(),
            plugin_host::DEFAULT_TIMEOUT,
        ) {
            session.consecutive_failures = session.consecutive_failures.saturating_add(1);
            return Err(e);
        }
        Ok(proc)
    }

    /// Return a process whose search succeeded to its session and reset
    /// its consecutive-failure counter. Returns any displaced process so
    /// the caller can shut it down outside the lock.
    fn finish_plugin_search_success(
        &mut self,
        plugin_id: &str,
        proc: PluginProcess,
    ) -> Option<PluginProcess> {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        let previous = session.proc.replace(proc);
        session.consecutive_failures = 0;
        previous
    }

    /// Count one consecutive failure for `plugin_id` after a failed/timed
    /// out search. The caller must already have removed the bad process
    /// from the session and shut it down (best effort; `shutdown`/`Drop`
    /// kill a stuck child) so it is never reused.
    fn record_plugin_search_failure(&mut self, plugin_id: &str) {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        session.consecutive_failures = session.consecutive_failures.saturating_add(1);
    }

    /// Clear buffered input, its deadline, and any undelivered injection.
    fn clear_buffer_state(&mut self) {
        self.buffer.clear();
        self.submit_pending = false;
        self.buffer_deadline = None;
        self.pending_injection = None;
    }

    /// Move buffered `(text, submit)` into `pending_injection` for GUI
    /// delivery via the next `state` poll (mirrors Python `flush_buffer`:
    /// emit only when there is text or a pending submit).
    fn flush_buffer_to_pending(&mut self) {
        self.buffer_deadline = None;
        if self.buffer.is_empty() && !self.submit_pending {
            return;
        }
        self.pending_injection = Some((std::mem::take(&mut self.buffer), self.submit_pending));
        self.submit_pending = false;
        self.version += 1;
        self.write_buffer_file();
    }

    /// Auto-flush when the `bufferTimeoutMs` deadline has passed. Checked
    /// on every command; the GUI polls `state` every 250ms, which drives it.
    fn flush_if_expired(&mut self) {
        if matches!(self.buffer_deadline, Some(deadline) if deadline <= std::time::Instant::now()) {
            self.flush_buffer_to_pending();
        }
    }

    fn rebuild_commands(&mut self) {
        self.commands = build_command_registry(&self.plugins);
    }

    fn command_entry(&self, name: &str) -> Option<CommandEntry> {
        self.commands.get(name).cloned()
    }

    fn clear_caches(&mut self) -> Value {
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
                    self.finish_plugin_search_success(&plugin_id, proc);
                    cleared.push(json!({"plugin": plugin_id, "ok": true, "result": result}));
                }
                Err(e) => {
                    let unsupported = e.contains("unknown_method") || e.contains("unknown method");
                    if unsupported {
                        // Plugin has no clear_cache hook; process is healthy.
                        self.finish_plugin_search_success(&plugin_id, proc);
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

    fn apply_buffered_key(&mut self, key: &str) {
        if key == "Escape" {
            self.clear_buffer_state();
            self.visible = false;
            self.write_buffer_file();
            return;
        }
        if key == "Backspace" {
            self.buffer.pop();
            // Continued editing cancels an armed submit (the GUI submits
            // live on Return, unlike Python's flush-only delivery).
            self.submit_pending = false;
            self.version += 1;
        } else if key == "Return" {
            self.submit_pending = true;
            self.version += 1;
        } else if key.chars().count() == 1 {
            let ch = key.chars().next().unwrap();
            if ch.is_alphanumeric() || " -.".contains(ch) {
                self.buffer.push(ch);
                self.submit_pending = false;
                self.version += 1;
            }
        }
        self.write_buffer_file();
    }

    fn write_buffer_file(&self) {
        if self.buffer_path.as_os_str().is_empty() {
            return;
        }
        if let Some(parent) = self.buffer_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&self.buffer_path, &self.buffer) {
            eprintln!(
                "warning: failed to write buffer file {}: {e}",
                self.buffer_path.display()
            );
        }
    }
}

/// Minimal shell-like split for exec strings (no shell execution).
fn shell_split_like(s: &str) -> Vec<String> {
    // Reuse apps' behavior by splitting on whitespace with basic quote handling.
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    } else {
                        cur.push('\\');
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => quote = Some(c),
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Run IPC server loop. Runs until process is killed.
pub fn serve(socket: &Path) -> Result<(), String> {
    if let Some(parent) = socket.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create runtime dir {}: {e}", parent.display()))?;
    }
    if socket.exists() {
        // Don't hijack a live socket; only clear stale ones.
        match UnixStream::connect(socket) {
            Ok(_) => return Err(format!("socket already in use: {}", socket.display())),
            Err(_) => {
                let _ = std::fs::remove_file(socket);
            }
        }
    }
    let listener =
        UnixListener::bind(socket).map_err(|e| format!("cannot bind {}: {e}", socket.display()))?;
    eprintln!("neoscope-rs daemon listening on {}", socket.display());
    let config = Config::load();
    let discovered = plugins::discover_plugins(&config);
    let mut st = DaemonState {
        buffer_path: crate::paths::buffer_path(),
        apps: apps::load_desktop_apps(),
        config,
        plugins: discovered,
        ..Default::default()
    };
    st.rebuild_commands();
    let state = Arc::new(Mutex::new(st));
    {
        let state = lock_state(&state);
        eprintln!(
            "indexed apps={} plugins={}",
            state.apps.len(),
            state.plugins.len()
        );
    }
    for conn in listener.incoming() {
        let conn = match conn {
            Ok(c) => c,
            Err(e) => {
                eprintln!("warning: accept failed: {e}");
                continue;
            }
        };
        // One thread per connection: a silent/stalled client blocks only
        // its own thread (bounded by `IPC_READ_TIMEOUT`), never accept.
        let conn_state = Arc::clone(&state);
        std::thread::spawn(move || {
            if let Err(e) = handle_conn(conn, &conn_state) {
                eprintln!("warning: ipc error: {e}");
            }
        });
    }
    lock_state(&state).stop_all_plugins();
    let _ = std::fs::remove_file(socket);
    Ok(())
}

/// Lock the shared daemon state, recovering from a poisoned mutex (a
/// panicked connection thread must not wedge the daemon).
fn lock_state(state: &Mutex<DaemonState>) -> MutexGuard<'_, DaemonState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn plugin_activate(
    plugin_dir: &Path,
    exec: &str,
    payload: Value,
    secondary: bool,
    section: Value,
    options: Value,
) -> Result<Value, String> {
    let mut proc = PluginProcess::spawn(plugin_dir, exec)?;
    let _ = proc.init(plugin_dir, section, options, plugin_host::DEFAULT_TIMEOUT)?;
    let result = proc.activate(payload, secondary, plugin_host::DEFAULT_TIMEOUT)?;
    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    Ok(result)
}

fn plugin_action(
    plugin_dir: &Path,
    exec: &str,
    action: &str,
    payload: Value,
    section: Value,
    options: Value,
) -> Result<Value, String> {
    let mut proc = PluginProcess::spawn(plugin_dir, exec)?;
    let _ = proc.init(plugin_dir, section, options, plugin_host::DEFAULT_TIMEOUT)?;
    let result = proc.action(action, payload, plugin_host::DEFAULT_TIMEOUT)?;
    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    Ok(result)
}

enum PreparedPluginJob {
    Ready {
        plugin_id: String,
        proc: PluginProcess,
        section: Value,
        options: Value,
    },
    Spawn {
        plugin_id: String,
        plugin_dir: std::path::PathBuf,
        exec: String,
        section: Value,
        options: Value,
    },
}

impl PreparedPluginJob {
    fn plugin_id(&self) -> &str {
        match self {
            Self::Ready { plugin_id, .. } | Self::Spawn { plugin_id, .. } => plugin_id,
        }
    }
}

fn handle_search_unlocked(state: &Arc<Mutex<DaemonState>>, msg: &Value) -> (Value, bool, u64) {
    let timing_start = std::time::Instant::now();
    let query = msg.get("query").and_then(Value::as_str).unwrap_or("");
    let apps_only = msg.get("appsOnly").and_then(Value::as_bool) == Some(true);
    let command_mode = query.trim_start().starts_with('/');

    enum Slot {
        Failed(String, String),
        Job(usize),
    }

    let (mut results, jobs, slots, reload_gen, plugins_start) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        let limit = msg
            .get("limit")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(st.config.max_results as usize);
        let results: Vec<Value> = if command_mode {
            Vec::new()
        } else {
            apps::search_apps(&st.apps, query, limit)
                .into_iter()
                .map(|app| {
                    json!({
                        "kind": "app",
                        "plugin": "",
                        "title": app.name,
                        "subtitle": app.exec,
                        "icon": app.icon,
                        "searchBarIcon": "",
                        "uiSlot": "",
                        "payload": {"exec": app.exec, "terminal": app.terminal}
                    })
                })
                .collect()
        };

        if query.trim().is_empty() {
            crate::timing::log_line(format!(
                "daemon search empty total={:.2}ms results={}",
                timing_start.elapsed().as_secs_f64() * 1000.0,
                results.len()
            ));
            return (
                json!({"ok": true, "results": results}),
                st.visible,
                st.version,
            );
        }

        if apps_only {
            crate::timing::log_line(format!(
                "daemon search apps-only total={:.2}ms results={}",
                timing_start.elapsed().as_secs_f64() * 1000.0,
                results.len()
            ));
            return (
                json!({"ok": true, "results": results}),
                st.visible,
                st.version,
            );
        }

        let plugins_start = std::time::Instant::now();
        let app_count = results.len();
        let plugin_order: Vec<usize> = if command_mode {
            (0..st.plugins.len()).collect()
        } else {
            crate::plugins::order_for_normal_search(&st.plugins)
        };

        let mut jobs: Vec<PreparedPluginJob> = Vec::new();
        let mut slots: Vec<Slot> = Vec::new();
        for idx in plugin_order {
            let (plugin_id, plugin_dir, exec, options) = {
                let plugin = &st.plugins[idx];
                if command_mode && plugin.manifest.command_prefixes.is_empty() {
                    continue;
                }
                if plugin.manifest.show_when == "no_results" && app_count > 0 {
                    continue;
                }
                let Some(exec) = plugin.manifest.exec.clone() else {
                    continue;
                };
                let options = plugin
                    .manifest
                    .raw
                    .get("options")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                (
                    plugin.manifest.id.clone(),
                    plugin.dir.clone(),
                    exec,
                    options,
                )
            };
            let section = st
                .config
                .plugins
                .get(&plugin_id)
                .cloned()
                .unwrap_or_else(|| Value::Object(Default::default()));

            let session = st.plugin_sessions.entry(plugin_id.clone()).or_default();
            if let Some(proc) = session.proc.as_mut() {
                if !proc.is_running() {
                    session.proc = None;
                    session.consecutive_failures = session.consecutive_failures.saturating_add(1);
                }
            }
            if let Some(proc) = session.proc.take() {
                slots.push(Slot::Job(jobs.len()));
                jobs.push(PreparedPluginJob::Ready {
                    plugin_id,
                    proc,
                    section,
                    options,
                });
            } else if session.consecutive_failures >= MAX_PLUGIN_RESTARTS {
                let err = format!(
                    "plugin {plugin_id} restart limit exceeded after {} consecutive failures",
                    session.consecutive_failures
                );
                slots.push(Slot::Failed(plugin_id, err));
            } else {
                slots.push(Slot::Job(jobs.len()));
                jobs.push(PreparedPluginJob::Spawn {
                    plugin_id,
                    plugin_dir,
                    exec,
                    section,
                    options,
                });
            }
        }
        (results, jobs, slots, st.reload_generation, plugins_start)
    };

    type PluginJobOutcome = Result<(PluginProcess, Result<Value, String>), String>;

    let job_ids: Vec<String> = jobs.iter().map(|j| j.plugin_id().to_string()).collect();
    let mut outcomes: Vec<Option<PluginJobOutcome>> = (0..jobs.len()).map(|_| None).collect();

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(jobs.len());
        for job in jobs {
            handles.push(scope.spawn(move || match job {
                PreparedPluginJob::Ready {
                    mut proc,
                    section,
                    options,
                    ..
                } => {
                    let result = proc.search(
                        query,
                        section,
                        options,
                        Value::Array(vec![]),
                        plugin_host::DEFAULT_TIMEOUT,
                    );
                    Ok((proc, result))
                }
                PreparedPluginJob::Spawn {
                    plugin_dir,
                    exec,
                    section,
                    options,
                    ..
                } => {
                    let mut proc = PluginProcess::spawn(&plugin_dir, &exec)?;
                    proc.init(
                        &plugin_dir,
                        section.clone(),
                        options.clone(),
                        plugin_host::DEFAULT_TIMEOUT,
                    )?;
                    let result = proc.search(
                        query,
                        section,
                        options,
                        Value::Array(vec![]),
                        plugin_host::DEFAULT_TIMEOUT,
                    );
                    Ok((proc, result))
                }
            }));
        }
        for (job_idx, handle) in handles.into_iter().enumerate() {
            if let Ok(outcome) = handle.join() {
                outcomes[job_idx] = Some(outcome);
            }
        }
    });

    let mut procs_to_shutdown: Vec<PluginProcess> = Vec::new();
    let (visible, version) = {
        let mut st = lock_state(state);
        let same_generation = st.reload_generation == reload_gen;
        for slot in slots {
            match slot {
                Slot::Failed(plugin_id, e) => {
                    eprintln!("warning: plugin {} search failed: {e}", plugin_id);
                }
                Slot::Job(job_idx) => {
                    let plugin_id = &job_ids[job_idx];
                    match outcomes[job_idx].take() {
                        Some(Ok((proc, Ok(result)))) => {
                            let items = result
                                .get("items")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            if same_generation {
                                if let Some(prev) = st.finish_plugin_search_success(plugin_id, proc)
                                {
                                    procs_to_shutdown.push(prev);
                                }
                            } else {
                                procs_to_shutdown.push(proc);
                            }
                            results.extend(items);
                        }
                        Some(Ok((proc, Err(e)))) => {
                            eprintln!("warning: plugin {} search failed: {e}", plugin_id);
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                            procs_to_shutdown.push(proc);
                        }
                        Some(Err(e)) => {
                            eprintln!("warning: plugin {} search failed: {e}", plugin_id);
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                        }
                        None => {
                            eprintln!(
                                "warning: plugin {} search failed: worker thread panicked",
                                plugin_id
                            );
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                        }
                    }
                }
            }
        }
        (st.visible, st.version)
    };

    for mut proc in procs_to_shutdown {
        let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    }

    crate::timing::log_line(format!(
        "daemon search full total={:.2}ms plugins={:.2}ms results={} command_mode={}",
        timing_start.elapsed().as_secs_f64() * 1000.0,
        plugins_start.elapsed().as_secs_f64() * 1000.0,
        results.len(),
        command_mode
    ));
    (json!({"ok": true, "results": results}), visible, version)
}

fn prepare_plugin_exec(
    st: &DaemonState,
    plugin_id: &str,
) -> Result<(std::path::PathBuf, String, Value, Value), Value> {
    if plugin_id.trim().is_empty() {
        return Err(json!({"ok": false, "error": "missing plugin"}));
    }
    let Some(plugin) = st.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
        return Err(json!({"ok": false, "error": format!("unknown plugin: {plugin_id}")}));
    };
    let Some(exec) = plugin.manifest.exec.clone() else {
        return Err(
            json!({"ok": false, "error": format!("plugin '{}' has no exec", plugin.manifest.id)}),
        );
    };
    let section = st
        .config
        .plugins
        .get(&plugin.manifest.id)
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    let options = plugin
        .manifest
        .raw
        .get("options")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    Ok((plugin.dir.clone(), exec, section, options))
}

fn handle_activate_unlocked(state: &Arc<Mutex<DaemonState>>, msg: &Value) -> (Value, bool, u64) {
    let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
    let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));
    let secondary = msg
        .get("secondary")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (prepared, visible, version) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        (prepare_plugin_exec(&st, plugin_id), st.visible, st.version)
    };

    let (plugin_dir, exec, section, options) = match prepared {
        Ok(v) => v,
        Err(resp) => return (resp, visible, version),
    };
    let resp = match plugin_activate(&plugin_dir, &exec, payload, secondary, section, options) {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(e) => json!({"ok": false, "error": e}),
    };
    (resp, visible, version)
}

fn handle_action_unlocked(state: &Arc<Mutex<DaemonState>>, msg: &Value) -> (Value, bool, u64) {
    let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
    let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
    let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));

    let (prepared, visible, version) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        let res = if action.trim().is_empty() {
            Err(json!({"ok": false, "error": "missing action"}))
        } else {
            prepare_plugin_exec(&st, plugin_id)
        };
        (res, st.visible, st.version)
    };

    let (plugin_dir, exec, section, options) = match prepared {
        Ok(v) => v,
        Err(resp) => return (resp, visible, version),
    };
    let resp = match plugin_action(&plugin_dir, &exec, action, payload, section, options) {
        Ok(result) => {
            let handled = result
                .get("handled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            json!({"ok": true, "handled": handled, "result": result})
        }
        Err(e) => json!({"ok": false, "error": e}),
    };
    (resp, visible, version)
}

fn handle_ipc(state: &Arc<Mutex<DaemonState>>, msg: &Value) -> (Value, bool, u64) {
    let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
    match cmd {
        "search" => handle_search_unlocked(state, msg),
        "activate" => handle_activate_unlocked(state, msg),
        "action" => handle_action_unlocked(state, msg),
        _ => {
            let mut st = lock_state(state);
            let resp = st.handle(msg);
            (resp, st.visible, st.version)
        }
    }
}

fn handle_conn(mut conn: UnixStream, state: &Arc<Mutex<DaemonState>>) -> Result<(), String> {
    conn.set_read_timeout(Some(IPC_READ_TIMEOUT))
        .map_err(|e| e.to_string())?;
    // Read before touching shared state: a silent/stalled client times
    // out here (error propagated, connection dropped by caller thread)
    // without holding the lock or blocking other connections.
    let mut reader = BufReader::new(conn.try_clone().map_err(|e| e.to_string())?);
    let line = read_line_bounded(&mut reader, MAX_IPC_REQUEST_BYTES).map_err(|e| e.to_string())?;
    let msg: Value = serde_json::from_str(line.trim()).unwrap_or_else(|_| json!({}));
    let (resp, visible, version) = handle_ipc(state, &msg);
    let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
    eprintln!(
        "ipc cmd={} visible={} version={} buffer=<hidden>",
        cmd, visible, version
    );
    let out = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
    conn.write_all(out.as_bytes())
        .and_then(|_| conn.write_all(b"\n"))
        .and_then(|_| conn.flush())
        .map_err(|e| e.to_string())?;
    Ok(())
}
