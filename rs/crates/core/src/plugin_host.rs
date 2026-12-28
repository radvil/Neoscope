//! Minimal JSONL plugin host (protocol v4).
//!
//! Spawns a plugin executable, exchanges JSONL request/response messages
//! over stdin/stdout, and enforces per-request timeouts. A bad/hung plugin
//! is reported as an error to the caller; it must not panic the core.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use neoscope_plugin_sdk::{encode_line, Request, Response};
use serde_json::{json, Value};

/// Default per-request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_PLUGIN_LINE_BYTES: usize = 4 * 1024 * 1024;

#[cfg(unix)]
fn set_nonblocking(fd: &impl std::os::unix::io::AsRawFd) -> std::io::Result<()> {
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_GETFL: i32 = 3;
    const F_SETFL: i32 = 4;
    const O_NONBLOCK: i32 = 0o4000;
    let raw = fd.as_raw_fd();
    let flags = unsafe { fcntl(raw, F_GETFL) };
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if unsafe { fcntl(raw, F_SETFL, flags | O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// A running plugin process.
pub struct PluginProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<std::io::Result<String>>,
    next_id: u64,
    reader_stop: Arc<AtomicBool>,
}

impl PluginProcess {
    /// Spawn plugin executable `exec` (relative to `plugin_dir`) with piped stdio.
    pub fn spawn(plugin_dir: &Path, exec: &str) -> Result<Self, String> {
        if exec.trim().is_empty() {
            return Err("plugin exec is empty".to_string());
        }
        let exec_path = plugin_dir.join(exec);
        let exec_path = std::fs::canonicalize(&exec_path).unwrap_or(exec_path);
        let mut cmd = Command::new(&exec_path);
        cmd.current_dir(plugin_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn {}: {e}", exec_path.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "plugin stdin not captured".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "plugin stdout not captured".to_string())?;
        let (tx, rx) = mpsc::channel();
        let reader_stop = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&reader_stop);
        set_nonblocking(&stdout).map_err(|e| format!("plugin stdout nonblocking: {e}"))?;
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line: Vec<u8> = Vec::new();
            loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                match reader.fill_buf() {
                    Ok([]) => {
                        if !line.is_empty() {
                            if let Ok(s) = String::from_utf8(std::mem::take(&mut line)) {
                                let _ = tx.send(Ok(s));
                            }
                        }
                        break;
                    }
                    Ok(available) => {
                        let (take, found_newline) = match available.iter().position(|&b| b == b'\n')
                        {
                            Some(pos) => (pos + 1, true),
                            None => (available.len(), false),
                        };
                        if line.len() + take > MAX_PLUGIN_LINE_BYTES {
                            let _ = tx.send(Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "line too long",
                            )));
                            break;
                        }
                        line.extend_from_slice(&available[..take]);
                        reader.consume(take);
                        if found_newline {
                            let raw = std::mem::take(&mut line);
                            match String::from_utf8(raw) {
                                Ok(s) => {
                                    if tx.send(Ok(s)).is_err() {
                                        break;
                                    }
                                }
                                Err(e) => {
                                    let _ = tx.send(Err(std::io::Error::new(
                                        std::io::ErrorKind::InvalidData,
                                        e,
                                    )));
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            stdin: Some(stdin),
            rx,
            next_id: 1,
            reader_stop,
        })
    }

    /// Send `init` and return the result value.
    pub fn init(
        &mut self,
        plugin_dir: &Path,
        config: Value,
        options: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let params = json!({
            "pluginDir": plugin_dir.to_string_lossy(),
            "config": config,
            "options": options,
        });
        self.call("init", params, timeout)
    }

    /// Send `search` and return the result value.
    pub fn search(
        &mut self,
        query: &str,
        config: Value,
        options: Value,
        commands: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let params = json!({
            "query": query,
            "options": options,
            "config": config,
            "commands": commands,
        });
        self.call("search", params, timeout)
    }

    /// Send `activate` and return the result value.
    pub fn activate(
        &mut self,
        payload: Value,
        secondary: bool,
        timeout: Duration,
    ) -> Result<Value, String> {
        let params = json!({
            "payload": payload,
            "secondary": secondary,
        });
        self.call("activate", params, timeout)
    }

    /// Send `action` and return the result value.
    pub fn action(
        &mut self,
        action: &str,
        payload: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let params = json!({
            "action": action,
            "payload": payload,
        });
        self.call("action", params, timeout)
    }

    /// Send `clear_cache` and return the result value.
    pub fn clear_cache(&mut self, timeout: Duration) -> Result<Value, String> {
        self.call("clear_cache", json!({}), timeout)
    }

    /// Send `shutdown` (best effort) and wait for exit.
    pub fn shutdown(&mut self, timeout: Duration) -> Result<(), String> {
        let _ = self.call("shutdown", json!({}), timeout);
        self.wait_exit(timeout)
    }

    /// Whether the plugin process is still running (reaps it if exited).
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Send a request and wait for a matching response.
    pub fn call(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = Request {
            id,
            method: method.to_string(),
            params,
        };
        let line = encode_line(&req).map_err(|e| format!("encode request: {e}"))?;
        self.write_bounded(line.as_bytes(), timeout)?;

        let deadline = std::time::Instant::now() + timeout;
        loop {
            let now = std::time::Instant::now();
            if now >= deadline {
                let _ = self.kill();
                return Err(format!("timeout waiting for plugin response to '{method}'"));
            }
            let remaining = deadline.saturating_duration_since(now);
            let msg = self.rx.recv_timeout(remaining).map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => {
                    let _ = self.kill();
                    format!("timeout waiting for plugin response to '{method}'")
                }
                mpsc::RecvTimeoutError::Disconnected => {
                    format!("plugin closed stdout before responding to '{method}'")
                }
            })?;
            let line = msg.map_err(|e| format!("read plugin stdout: {e}"))?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let resp: Response = serde_json::from_str(trimmed)
                .map_err(|e| format!("invalid plugin response: {e}: {trimmed:?}"))?;
            if resp.id != id {
                return Err(format!(
                    "plugin protocol error: expected response id {id}, got {}",
                    resp.id
                ));
            }
            if let Some(err) = resp.error {
                return Err(format!("plugin error {}: {}", err.code, err.message));
            }
            return Ok(resp.result.unwrap_or(Value::Null));
        }
    }

    fn write_bounded(&mut self, data: &[u8], timeout: Duration) -> Result<(), String> {
        let Some(mut stdin) = self.stdin.take() else {
            return Err("plugin stdin unavailable".to_string());
        };
        let bytes = data.to_vec();
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let res = stdin.write_all(&bytes).and_then(|_| stdin.flush());
            let _ = tx.send(stdin);
            res
        });
        match rx.recv_timeout(timeout) {
            Ok(stdin) => {
                self.stdin = Some(stdin);
                match handle.join() {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(e)) => Err(format!("write to plugin: {e}")),
                    Err(_) => Err("plugin writer thread panicked".to_string()),
                }
            }
            Err(_) => {
                let _ = self.kill();
                let _ = handle.join();
                if let Ok(stdin) = rx.try_recv() {
                    self.stdin = Some(stdin);
                }
                Err("timeout writing to plugin".to_string())
            }
        }
    }

    fn wait_exit(&mut self, timeout: Duration) -> Result<(), String> {
        let start = std::time::Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(_status)) => return Ok(()),
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = self.kill();
                        return Err("timeout waiting for plugin exit".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(format!("wait plugin: {e}")),
            }
        }
    }

    fn kill(&mut self) -> Result<(), String> {
        self.reader_stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }
}

impl Drop for PluginProcess {
    fn drop(&mut self) {
        self.reader_stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
