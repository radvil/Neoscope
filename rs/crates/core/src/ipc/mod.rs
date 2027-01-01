//! Minimal Unix-socket JSON IPC for the Rust daemon and CLI.
//!
//! Protocol: request `{"cmd":"...","args":...}` / response
//! `{"ok":true/false,...}` as JSON lines.

mod client;
mod lifecycle;
mod search;

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

pub use client::{send_request, send_request_streaming};

use client::{read_line_bounded, MAX_IPC_REQUEST_BYTES};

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

/// Write end of the shutdown self-pipe (T5), or -1 when `serve` is not
/// running. The signal handler writes one byte here to wake `poll`.
static SHUTDOWN_WFD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn request_shutdown(_sig: i32) {
    SHUTDOWN.store(true, Ordering::SeqCst);
    let fd = SHUTDOWN_WFD.load(Ordering::SeqCst);
    if fd >= 0 {
        extern "C" {
            fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
        }
        // SAFETY: `write` is async-signal-safe, the fd is the non-blocking
        // self-pipe write end (so this cannot block), and the buffer is a
        // valid single byte for the call.
        unsafe {
            write(fd, b"s".as_ptr().cast(), 1);
        }
    }
}

fn install_signal_handlers() {
    extern "C" {
        fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
    }
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    // SAFETY: `request_shutdown` only performs async-signal-safe operations
    // (atomic store, one-byte self-pipe write).
    unsafe {
        signal(SIGINT, request_shutdown);
        signal(SIGTERM, request_shutdown);
    }
}

/// Self-pipe created before installing signal handlers so the accept loop
/// can `poll` the listener and shutdown signal together (T5).
struct ShutdownPipe {
    read_fd: i32,
    write_fd: i32,
}

impl ShutdownPipe {
    fn new() -> std::io::Result<Self> {
        extern "C" {
            fn pipe(fds: *mut i32) -> i32;
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        const F_GETFL: i32 = 3;
        const F_SETFL: i32 = 4;
        const O_NONBLOCK: i32 = 0o4000;
        let mut fds = [-1i32; 2];
        // SAFETY: `pipe` writes two valid fds into `fds` on success.
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let pipe = Self {
            read_fd: fds[0],
            write_fd: fds[1],
        };
        for fd in [pipe.read_fd, pipe.write_fd] {
            // SAFETY: `fd` is a fresh pipe end owned by `pipe`.
            let flags = unsafe { fcntl(fd, F_GETFL) };
            if flags < 0 || unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } < 0 {
                let err = std::io::Error::last_os_error();
                pipe.close();
                return Err(err);
            }
        }
        Ok(pipe)
    }

    fn close(&self) {
        extern "C" {
            fn close(fd: i32) -> i32;
        }
        // SAFETY: both fds are owned pipe ends not used after this call.
        unsafe {
            close(self.read_fd);
            close(self.write_fd);
        }
    }
}

/// `poll` until any of `fds` is readable/hung up, or `timeout_ms`
/// elapses (-1 waits forever). Returns one ready flag per fd, retrying
/// on EINTR.
fn poll_ready(fds: &[i32], timeout_ms: i32) -> std::io::Result<Vec<bool>> {
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    extern "C" {
        fn poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
    }
    const POLLIN: i16 = 0x001;
    const POLLERR: i16 = 0x008;
    const POLLHUP: i16 = 0x010;
    loop {
        let mut pfds: Vec<PollFd> = fds
            .iter()
            .map(|fd| PollFd {
                fd: *fd,
                events: POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: `pfds` is a valid array of initialized structs.
        let rc = unsafe { poll(pfds.as_mut_ptr(), pfds.len() as u64, timeout_ms) };
        if rc >= 0 {
            return Ok(pfds
                .iter()
                .map(|pfd| pfd.revents & (POLLIN | POLLERR | POLLHUP) != 0)
                .collect());
        }
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

/// Per-plugin ownership gate (T1): at most one caller owns the plugin
/// process at a time. Searches register a token that supersedes earlier
/// still-waiting searches, so only the latest pending query ever runs;
/// `activate`/`action` simply wait their turn instead of failing "busy".
/// The gate is awaited without holding the global daemon lock.
pub struct PluginGate {
    state: Mutex<PluginGateState>,
    cv: Condvar,
}

#[derive(Default)]
struct PluginGateState {
    busy: bool,
    latest_search: u64,
}

impl Default for PluginGate {
    fn default() -> Self {
        Self {
            state: Mutex::new(PluginGateState::default()),
            cv: Condvar::new(),
        }
    }
}

impl PluginGate {
    fn lock_gate(&self) -> std::sync::MutexGuard<'_, PluginGateState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Register a new full search as the latest for this plugin and wake
    /// any earlier waiter so it can abandon its superseded query.
    pub(crate) fn register_search(&self) -> u64 {
        let token = {
            let mut st = self.lock_gate();
            st.latest_search = st.latest_search.wrapping_add(1);
            st.latest_search
        };
        self.cv.notify_all();
        token
    }

    /// Wait until the plugin is free, then claim it for search `token`.
    /// Returns `false` without claiming when a newer search superseded
    /// `token` while waiting.
    pub(crate) fn acquire_search(&self, token: u64) -> bool {
        let mut st = self.lock_gate();
        loop {
            if st.latest_search != token {
                return false;
            }
            if !st.busy {
                st.busy = true;
                return true;
            }
            st = self.cv.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Wait until the plugin is free, then claim it (activate/action/
    /// clear_cache). Never superseded by searches.
    pub(crate) fn acquire(&self) {
        let mut st = self.lock_gate();
        while st.busy {
            st = self.cv.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.busy = true;
    }

    /// Release the plugin after its session state has been updated under
    /// the global lock, waking the latest search / next caller.
    pub(crate) fn release(&self) {
        {
            let mut st = self.lock_gate();
            st.busy = false;
        }
        self.cv.notify_all();
    }
}

/// Persistent per-plugin session: the reused process (if any) plus its
/// consecutive-failure count toward `MAX_PLUGIN_RESTARTS`.
#[derive(Default)]
pub struct PluginSession {
    /// Reused plugin process, if currently spawned and not yet evicted.
    pub proc: Option<PluginProcess>,
    /// Consecutive failures since the last successful search.
    pub consecutive_failures: u32,
    /// Ownership gate; cloned out of the global lock so callers can wait
    /// for the plugin without blocking the rest of the daemon.
    pub gate: Arc<PluginGate>,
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
    /// Live window snapshot taken when the overlay opens (KWin WindowsRunner)
    /// used to badge/focus running apps while `focusExistingWindow` is on.
    pub window_snapshot: Vec<apps::WindowInfo>,
    /// Virtual desktop count prefetched on panel open (0 = unknown);
    /// only fetched while `openAppOnDesktop` is enabled.
    pub desktop_count: usize,
    /// Current virtual desktop (1-based, 0 = unknown), prefetched with
    /// `desktop_count` on panel open.
    pub current_desktop: i32,
    /// Loaded config.
    pub config: Config,
    /// Discovered plugins.
    pub plugins: Vec<DiscoveredPlugin>,
    /// Resolved plugin prefix registry (built at boot/reload).
    pub runtime_registry: plugins::PluginRuntimeRegistry,
    /// Persistent (reused) plugin sessions, keyed by plugin id.
    pub plugin_sessions: HashMap<String, PluginSession>,
    /// Incremented on `reload` so in-flight searches don't re-insert stale processes.
    reload_generation: u64,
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

/// EXPERIMENTAL background mover for Alt+N launches: wait for a NEW
/// window of `entry` (id not in `before`), focus it, press KWin's
/// `Window to Desktop {target}` shortcut, then switch back only if the
/// user is still on `target` (never yank them). Aborts silently (one
/// log line) when no new window appears — e.g. a single-instance app
/// re-presented an existing window, which must not be moved.
fn move_new_window_to_desktop(
    entry: crate::apps::DesktopEntry,
    before: std::collections::HashSet<String>,
    target: i32,
    original: i32,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let found = loop {
        let snap = crate::apps::window_snapshot();
        if let Some(win) = crate::apps::match_window(&snap, &entry) {
            if !before.contains(&win.id) {
                break Some(win.id.clone());
            }
        }
        if std::time::Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(75));
    };
    let Some(window_id) = found else {
        eprintln!("neoscope: virtual-desktop move skipped: no new window for target {target}");
        return;
    };
    if !crate::apps::focus_window_by_id(&window_id) {
        eprintln!("neoscope: virtual-desktop move skipped: could not focus new window");
        return;
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    if !crate::apps::invoke_window_to_desktop(target) {
        eprintln!("neoscope: virtual-desktop move failed: shortcut invoke failed");
        return;
    }
    let cur = crate::apps::current_desktop();
    if cur == target && original > 0 && original != target {
        crate::apps::set_current_desktop(original);
    }
    eprintln!("neoscope: moved new window to desktop {target}");
}

impl DaemonState {
    /// Refresh the live-window snapshot used by app row badges and the
    /// enter-to-focus behavior. Clears it (and skips the KWin call) when
    /// `focusExistingWindow` is disabled.
    fn refresh_window_snapshot(&mut self) {
        if self.config.focus_existing_window {
            self.window_snapshot = apps::window_snapshot();
        } else {
            self.window_snapshot.clear();
        }
    }

    /// Prefetch desktop count + current desktop for Alt+N validation.
    /// One extra busctl call per panel open, only when the experimental
    /// `openAppOnDesktop` feature is enabled.
    fn refresh_desktop_info(&mut self) {
        if self.config.open_app_on_desktop {
            let entries = apps::runner_entries();
            self.desktop_count = apps::desktop_count_from_entries(&entries);
            self.current_desktop = apps::current_desktop();
        } else {
            self.desktop_count = 0;
            self.current_desktop = 0;
        }
    }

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
                self.refresh_window_snapshot();
                self.refresh_desktop_info();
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
                    self.refresh_window_snapshot();
                    self.refresh_desktop_info();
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
                    self.refresh_window_snapshot();
                    self.refresh_desktop_info();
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
                let window_id = msg
                    .get("windowId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                // EXPERIMENTAL Alt+N launch: a validated target desktop
                // different from the current one moves the new window
                // there after spawn (background mover below). The panel
                // has already closed by then via the normal launch path.
                let target_desktop: i64 = if self.config.open_app_on_desktop {
                    msg.get("targetDesktop")
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                } else {
                    0
                };
                let want_move = target_desktop > 0
                    && (self.desktop_count == 0 || target_desktop as usize <= self.desktop_count)
                    && target_desktop != i64::from(self.current_desktop);
                if !want_move
                    && !window_id.is_empty()
                    && self.config.focus_existing_window
                    && apps::focus_window_by_id(window_id)
                {
                    return json!({"ok": true, "focused": true});
                }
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
                    name_lower: String::new(),
                    exec: exec.to_string(),
                    exec_lower: exec.to_lowercase(),
                    exec_tokens: tokens,
                    icon: String::new(),
                    terminal,
                };
                match apps::launch_entry(&entry) {
                    Ok(pid) => {
                        if want_move {
                            let before: std::collections::HashSet<String> =
                                self.window_snapshot.iter().map(|w| w.id.clone()).collect();
                            let original = self.current_desktop;
                            let entry_for_mover = entry.clone();
                            std::thread::spawn(move || {
                                move_new_window_to_desktop(
                                    entry_for_mover,
                                    before,
                                    target_desktop as i32,
                                    original,
                                );
                            });
                        }
                        json!({"ok": true, "pid": pid})
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "state" => self.state_response(),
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
            "desktopCount": self.desktop_count,
            "currentDesktop": self.current_desktop,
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
    st.runtime_registry = plugins::PluginRuntimeRegistry::resolve(&st.plugins, &st.config);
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
    let shutdown_pipe =
        ShutdownPipe::new().map_err(|e| format!("cannot create shutdown pipe: {e}"))?;
    SHUTDOWN_WFD.store(shutdown_pipe.write_fd, Ordering::SeqCst);
    install_signal_handlers();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot set listener nonblocking: {e}"))?;
    let listener_fd = listener.as_raw_fd();
    let active_workers = Arc::new(AtomicUsize::new(0));
    while !SHUTDOWN.load(Ordering::SeqCst) {
        // Block until a connection arrives or SIGTERM/SIGINT writes to
        // the self-pipe (T5; no more 20 ms accept polling).
        match poll_ready(&[listener_fd, shutdown_pipe.read_fd], -1) {
            Ok(ready) => {
                if ready[1] {
                    break;
                }
                if !ready[0] {
                    continue;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("warning: poll failed: {e}");
                if SHUTDOWN.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
        }
        let conn = match listener.accept() {
            Ok((c, _)) => c,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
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
    SHUTDOWN_WFD.store(-1, Ordering::SeqCst);
    shutdown_pipe.close();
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
        "activate" => {
            let prev_seq = lock_state(&hub.state).state_seq;
            let out = search::handle_activate_unlocked(&hub.state, msg);
            if lock_state(&hub.state).state_seq != prev_seq {
                hub.state_cv.notify_all();
            }
            out
        }
        "action" => search::handle_action_unlocked(&hub.state, msg),
        "reload" | "reload_config" => lifecycle::handle_reload_unlocked(&hub.state),
        "clear_cache" => lifecycle::handle_clear_cache_unlocked(&hub.state),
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
    // Streaming search (T9): opted in per-request; writes one JSON line
    // per chunk (apps, each finished plugin, final) on this connection.
    if msg.get("cmd").and_then(Value::as_str) == Some("search")
        && msg.get("stream").and_then(Value::as_bool) == Some(true)
    {
        search::handle_search_streaming(&hub.state, &msg, &mut |chunk: &Value| {
            if let Ok(out) = serde_json::to_string(chunk) {
                let _ = conn
                    .write_all(out.as_bytes())
                    .and_then(|_| conn.write_all(b"\n"))
                    .and_then(|_| conn.flush());
            }
        });
        let (visible, version) = {
            let st = lock_state(&hub.state);
            (st.visible, st.version)
        };
        eprintln!(
            "ipc cmd=search(stream) visible={} version={} buffer=<hidden>",
            visible, version
        );
        return Ok(());
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn superseded_search_waiter_abandons_and_latest_acquires() {
        let gate = Arc::new(PluginGate::default());
        let first = gate.register_search();
        assert!(gate.acquire_search(first));

        let waiting_gate = Arc::clone(&gate);
        let (tx, rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let token = waiting_gate.register_search();
            let acquired = waiting_gate.acquire_search(token);
            tx.send(acquired).unwrap();
        });
        // Token 2 is waiting; token 3 supersedes it before release.
        std::thread::sleep(Duration::from_millis(50));
        let latest = gate.register_search();
        assert!(
            !rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            "superseded waiter must abandon without claiming"
        );
        waiter.join().unwrap();

        gate.release();
        assert!(gate.acquire_search(latest), "latest search must acquire");
    }

    #[test]
    fn poll_ready_times_out_and_reports_readable_fds() {
        use std::io::Write;
        use std::os::unix::net::UnixStream;

        let (a, mut b) = UnixStream::pair().unwrap();
        let (c, _d) = UnixStream::pair().unwrap();
        let fds = [a.as_raw_fd(), c.as_raw_fd()];
        assert_eq!(poll_ready(&fds, 30).unwrap(), vec![false, false]);

        b.write_all(b"x").unwrap();
        assert_eq!(poll_ready(&fds, 1_000).unwrap(), vec![true, false]);
    }

    #[test]
    fn acquire_waits_until_release() {
        let gate = Arc::new(PluginGate::default());
        let token = gate.register_search();
        assert!(gate.acquire_search(token));

        let other = Arc::clone(&gate);
        let (tx, rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            other.acquire();
            tx.send(()).unwrap();
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(100)).is_err(),
            "non-search acquire must wait while busy"
        );
        gate.release();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        waiter.join().unwrap();
    }
}
