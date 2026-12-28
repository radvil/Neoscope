//! Minimal Unix-socket JSON IPC for the Rust daemon and CLI.
//!
//! Protocol: request `{"cmd":"...","args":...}` / response
//! `{"ok":true/false,...}` as JSON lines.

mod client;
mod commands;
mod search;

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

pub use client::send_request;
pub use commands::{CommandAction, CommandEntry};

use client::{read_line_bounded, MAX_IPC_REQUEST_BYTES};
use commands::ArmedCommand;

use crate::apps::{self, DesktopEntry};
use crate::config::Config;
use crate::plugin_host::PluginProcess;
use crate::plugins::{self, DiscoveredPlugin};

/// Max consecutive spawn/init/search failures for one plugin before the
/// daemon stops (re)spawning it. Reset by a successful search or `reload`.
pub const MAX_PLUGIN_RESTARTS: u32 = 3;

/// How long a client connection may take to send its request line before
/// the connection is dropped (BUG-02).
pub const IPC_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum number of concurrent IPC connection workers.
pub const MAX_IPC_WORKERS: usize = 32;

/// Upper bound for a buffered-key auto-flush timeout (24h) so that
/// `Instant + Duration` can never overflow.
pub const MAX_BUFFER_TIMEOUT_MS: u64 = 24 * 60 * 60 * 1000;

/// Set by SIGTERM/SIGINT so the accept loop can shut down cleanly.
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn request_shutdown(_sig: i32) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    extern "C" {
        fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
    }
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    // SAFETY: `request_shutdown` only performs an async-signal-safe atomic store.
    unsafe {
        signal(SIGINT, request_shutdown);
        signal(SIGTERM, request_shutdown);
    }
}

/// Persistent per-plugin session: the reused process (if any) plus its
/// consecutive-failure count toward `MAX_PLUGIN_RESTARTS`.
pub struct PluginSession {
    /// Reused plugin process, if currently spawned and not yet evicted.
    pub proc: Option<PluginProcess>,
    /// Consecutive failures since the last successful search.
    pub consecutive_failures: u32,
    /// True while a search/clear_cache owns this plugin and holds its proc
    /// outside the session; prevents concurrent duplicate spawns.
    pub busy: bool,
}

impl Default for PluginSession {
    fn default() -> Self {
        Self {
            proc: None,
            consecutive_failures: 0,
            busy: false,
        }
    }
}

/// Shared daemon state protected by a `Mutex` during IPC handling.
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
    /// Monotonic sequence bumped whenever UI-visible state changes.
    pub state_seq: u64,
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

impl DaemonState {
    /// Handle one synchronous IPC command under lock.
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
                self.state_seq = self.state_seq.wrapping_add(1);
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
                self.state_seq = self.state_seq.wrapping_add(1);
                json!({"ok": true, "visible": self.visible})
            }
            "hide" => {
                self.visible = false;
                self.last_seed.clear();
                self.clear_buffer_state();
                self.state_seq = self.state_seq.wrapping_add(1);
                json!({"ok": true, "visible": self.visible})
            }
            "buffer_key" => {
                let key = msg.get("key").and_then(Value::as_str).unwrap_or("");
                if !self.visible {
                    self.visible = true;
                }
                self.apply_buffered_key(key);
                if self.visible {
                    let timeout_ms =
                        (self.config.buffer_timeout_ms.max(0) as u64).min(MAX_BUFFER_TIMEOUT_MS);
                    self.buffer_deadline = Some(
                        std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms),
                    );
                }
                self.state_seq = self.state_seq.wrapping_add(1);
                json!({"ok": true, "version": self.version, "buffer": self.buffer, "visible": self.visible})
            }
            "flush" => {
                self.flush_buffer_to_pending();
                self.state_seq = self.state_seq.wrapping_add(1);
                json!({"ok": true, "version": self.version, "buffer": self.buffer})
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
            "state" => self.state_response(),
            "commands" => self.list_commands_response(),
            "command" => self.handle_command_msg(msg),
            "arm_command" => self.handle_arm_command_msg(msg),
            _ => json!({"ok": false, "error": format!("unknown cmd: {cmd}")}),
        }
    }

    pub(super) fn state_response(&mut self) -> Value {
        let (injected_text, injected_submit, has_injection) = match self.pending_injection.take() {
            Some((text, submit)) => (text, submit, true),
            None => (String::new(), false, false),
        };
        json!({
            "ok": true,
            "seq": self.state_seq,
            "visible": self.visible,
            "seed": self.last_seed,
            "version": self.version,
            "buffer": self.buffer,
            "submitPending": self.submit_pending,
            "hasInjection": has_injection,
            "injectedText": injected_text,
            "injectedSubmit": injected_submit
        })
    }

    pub(super) fn clear_buffer_state(&mut self) {
        self.buffer.clear();
        self.submit_pending = false;
        self.buffer_deadline = None;
        self.pending_injection = None;
    }

    pub(super) fn flush_buffer_to_pending(&mut self) {
        self.buffer_deadline = None;
        if self.buffer.is_empty() && !self.submit_pending {
            return;
        }
        self.pending_injection = Some((std::mem::take(&mut self.buffer), self.submit_pending));
        self.submit_pending = false;
        self.version += 1;
        self.state_seq = self.state_seq.wrapping_add(1);
        self.write_buffer_file();
    }

    pub(super) fn flush_if_expired(&mut self) {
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
            self.submit_pending = false;
            self.version += 1;
        } else if key == "Return" {
            self.submit_pending = true;
            self.version += 1;
        } else if key.chars().count() == 1 {
            if let Some(ch) = key.chars().next() {
                if ch.is_alphanumeric() || " -.".contains(ch) {
                    self.buffer.push(ch);
                    self.submit_pending = false;
                    self.version += 1;
                }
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

struct DaemonHub {
    state: Mutex<DaemonState>,
    state_cv: Condvar,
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
    let hub = Arc::new(DaemonHub {
        state: Mutex::new(st),
        state_cv: Condvar::new(),
    });
    {
        let state = lock_state(&hub.state);
        eprintln!(
            "indexed apps={} plugins={}",
            state.apps.len(),
            state.plugins.len()
        );
    }
    install_signal_handlers();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot set listener nonblocking: {e}"))?;
    let active_workers = Arc::new(AtomicUsize::new(0));
    while !SHUTDOWN.load(Ordering::SeqCst) {
        let conn = match listener.accept() {
            Ok((c, _)) => c,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("warning: accept failed: {e}");
                continue;
            }
        };
        if active_workers.load(Ordering::SeqCst) >= MAX_IPC_WORKERS {
            let mut conn = conn;
            let _ = conn.write_all(b"{\"ok\":false,\"error\":\"server busy\"}\n");
            let _ = conn.flush();
            continue;
        }
        if let Err(e) = conn.set_nonblocking(false) {
            eprintln!("warning: ipc socket setup failed: {e}");
            continue;
        }
        let conn_hub = Arc::clone(&hub);
        let workers = Arc::clone(&active_workers);
        workers.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            struct WorkerGuard(Arc<AtomicUsize>);
            impl Drop for WorkerGuard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::SeqCst);
                }
            }
            let _guard = WorkerGuard(workers);
            if let Err(e) = handle_conn(conn, &conn_hub) {
                eprintln!("warning: ipc error: {e}");
            }
        });
    }
    lock_state(&hub.state).stop_all_plugins();
    let _ = std::fs::remove_file(socket);
    Ok(())
}

/// Lock the shared daemon state, recovering from a poisoned mutex.
pub(super) fn lock_state(state: &Mutex<DaemonState>) -> MutexGuard<'_, DaemonState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn handle_wait_state(hub: &Arc<DaemonHub>, msg: &Value) -> (Value, bool, u64) {
    let since = msg.get("since").and_then(Value::as_u64);
    let timeout_ms = msg
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(5000)
        .min(8000);
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);

    let mut st = lock_state(&hub.state);
    loop {
        st.flush_if_expired();
        let changed = since.is_none_or(|s| s != st.state_seq) || st.pending_injection.is_some();
        if changed {
            let resp = st.state_response();
            return (resp, st.visible, st.version);
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            let resp = st.state_response();
            return (resp, st.visible, st.version);
        }
        let mut wait_dur = deadline.saturating_duration_since(now);
        if let Some(buf_deadline) = st.buffer_deadline {
            wait_dur = wait_dur.min(buf_deadline.saturating_duration_since(now));
        }
        let (guard, _) = hub
            .state_cv
            .wait_timeout(st, wait_dur)
            .unwrap_or_else(|e| e.into_inner());
        st = guard;
    }
}

fn handle_ipc(hub: &Arc<DaemonHub>, msg: &Value) -> (Value, bool, u64) {
    let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
    match cmd {
        "wait_state" => handle_wait_state(hub, msg),
        "search" => search::handle_search_unlocked(&hub.state, msg),
        "activate" => search::handle_activate_unlocked(&hub.state, msg),
        "action" => search::handle_action_unlocked(&hub.state, msg),
        _ => {
            let mut st = lock_state(&hub.state);
            let prev_seq = st.state_seq;
            let resp = st.handle(msg);
            let seq_changed = st.state_seq != prev_seq || st.pending_injection.is_some();
            let out = (resp, st.visible, st.version);
            drop(st);
            if seq_changed {
                hub.state_cv.notify_all();
            }
            out
        }
    }
}

fn handle_conn(mut conn: UnixStream, hub: &Arc<DaemonHub>) -> Result<(), String> {
    conn.set_read_timeout(Some(IPC_READ_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(conn.try_clone().map_err(|e| e.to_string())?);
    let line = read_line_bounded(&mut reader, MAX_IPC_REQUEST_BYTES).map_err(|e| e.to_string())?;
    let msg: Value = serde_json::from_str(line.trim()).unwrap_or_else(|_| json!({}));
    let (resp, visible, version) = handle_ipc(hub, &msg);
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
