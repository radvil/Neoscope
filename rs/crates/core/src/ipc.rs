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
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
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
                let limit = msg.get("limit").and_then(Value::as_u64).unwrap_or(12) as usize;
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
                    Ok(child) => json!({"ok": true, "pid": child.id()}),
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
                match plugin_activate(plugin, exec, payload, secondary, section, options) {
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
                match plugin_action(plugin, exec, action, payload, section, options) {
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
                self.stop_all_plugins();
                self.config = Config::load();
                self.apps = apps::load_desktop_apps();
                self.plugins = plugins::discover_plugins(&self.config);
                json!({"ok": true, "reloaded": true, "apps": self.apps.len(), "plugins": self.plugins.len()})
            }
            "clear_cache" => {
                // No persistent plugin caches yet; rebuild app index.
                self.apps = apps::load_desktop_apps();
                json!({"ok": true, "cleared": [], "apps": self.apps.len()})
            }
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
                json!({"ok": true, "commands": []})
            }
            "command" => {
                let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
                if name.is_empty() {
                    return json!({"ok": false, "error": "missing command name"});
                }
                json!({"ok": false, "error": format!("unknown command: {name}")})
            }
            "arm_command" => {
                let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
                if name.is_empty() {
                    return json!({"ok": false, "error": "missing command name"});
                }
                json!({"ok": false, "error": format!("unknown command: {name}")})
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
    /// its consecutive-failure counter.
    fn finish_plugin_search_success(&mut self, plugin_id: &str, proc: PluginProcess) {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        session.proc = Some(proc);
        session.consecutive_failures = 0;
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
    let state = Arc::new(Mutex::new(DaemonState {
        buffer_path: crate::paths::buffer_path(),
        apps: apps::load_desktop_apps(),
        config,
        plugins: discovered,
        ..Default::default()
    }));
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
    plugin: &DiscoveredPlugin,
    exec: &str,
    payload: Value,
    secondary: bool,
    section: Value,
    options: Value,
) -> Result<Value, String> {
    let mut proc = PluginProcess::spawn(&plugin.dir, exec)?;
    let _ = proc.init(&plugin.dir, section, options, plugin_host::DEFAULT_TIMEOUT)?;
    let result = proc.activate(payload, secondary, plugin_host::DEFAULT_TIMEOUT)?;
    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    Ok(result)
}

fn plugin_action(
    plugin: &DiscoveredPlugin,
    exec: &str,
    action: &str,
    payload: Value,
    section: Value,
    options: Value,
) -> Result<Value, String> {
    let mut proc = PluginProcess::spawn(&plugin.dir, exec)?;
    let _ = proc.init(&plugin.dir, section, options, plugin_host::DEFAULT_TIMEOUT)?;
    let result = proc.action(action, payload, plugin_host::DEFAULT_TIMEOUT)?;
    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    Ok(result)
}

fn handle_conn(mut conn: UnixStream, state: &Arc<Mutex<DaemonState>>) -> Result<(), String> {
    conn.set_read_timeout(Some(IPC_READ_TIMEOUT))
        .map_err(|e| e.to_string())?;
    // Read before touching shared state: a silent/stalled client times
    // out here (error propagated, connection dropped by caller thread)
    // without holding the lock or blocking other connections.
    let mut reader = BufReader::new(conn.try_clone().map_err(|e| e.to_string())?);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let msg: Value = serde_json::from_str(line.trim()).unwrap_or_else(|_| json!({}));
    // Command execution stays serialized by the mutex (shared state and
    // plugin sessions are not safe to drive concurrently).
    let resp = {
        let mut state = lock_state(state);
        let resp = state.handle(&msg);
        let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
        eprintln!(
            "ipc cmd={} visible={} version={} buffer={:?}",
            cmd, state.visible, state.version, state.buffer
        );
        resp
    };
    let out = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
    conn.write_all(out.as_bytes())
        .and_then(|_| conn.write_all(b"\n"))
        .and_then(|_| conn.flush())
        .map_err(|e| e.to_string())?;
    Ok(())
}
