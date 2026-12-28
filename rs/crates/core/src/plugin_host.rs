//! Minimal JSONL plugin host (protocol v4).
//!
//! Spawns a plugin executable, exchanges JSONL request/response messages
//! over stdin/stdout, and enforces per-request timeouts. A bad/hung plugin
//! is reported as an error to the caller; it must not panic the core.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use neoscope_plugin_sdk::{encode_line, Request, Response};
use serde_json::{json, Value};

/// Default per-request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_PLUGIN_LINE_BYTES: usize = 4 * 1024 * 1024;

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

/// A running plugin process.
pub struct PluginProcess {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<std::io::Result<String>>,
    next_id: u64,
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
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_line_bounded(&mut reader, MAX_PLUGIN_LINE_BYTES) {
                    Ok(line) if line.is_empty() => break,
                    Ok(line) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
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
            stdin,
            rx,
            next_id: 1,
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
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("write to plugin: {e}"))?;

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
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }
}

impl Drop for PluginProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
