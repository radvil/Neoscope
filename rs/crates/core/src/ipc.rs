//! Minimal Unix-socket JSON IPC for the Rust rewrite.
//!
//! Protocol matches Audit: request `{"cmd":"...","args":...}` / response
//! `{"ok":true/false,...}` as JSON line. Socket is separate from the live
//! Python daemon (`neoscope-rs.sock`).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use serde_json::{json, Value};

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

/// Minimal daemon state (no UI).
#[derive(Debug, Default)]
pub struct DaemonState {
    /// Whether overlay is logically visible.
    pub visible: bool,
    /// Last injected seed/query.
    pub last_seed: String,
    /// Buffered typed text (no UI flush target yet).
    pub buffer: String,
    /// Whether Return was buffered (submit intent).
    pub submit_pending: bool,
    /// Buffer version counter.
    pub version: u64,
    /// Buffer file path (rs runtime path).
    pub buffer_path: std::path::PathBuf,
}

impl DaemonState {
    /// Handle one IPC command.
    pub fn handle(&mut self, msg: &Value) -> Value {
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
                    self.buffer.clear();
                    self.submit_pending = false;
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
                self.buffer.clear();
                self.submit_pending = false;
                json!({"ok": true, "visible": self.visible})
            }
            "buffer_key" => {
                let key = msg.get("key").and_then(Value::as_str).unwrap_or("");
                if !self.visible {
                    self.visible = true;
                }
                self.apply_buffered_key(key);
                json!({"ok": true, "version": self.version, "buffer": self.buffer, "visible": self.visible})
            }
            "flush" => {
                // No UI to inject into yet; clear buffer state and persist.
                self.buffer.clear();
                self.submit_pending = false;
                self.write_buffer_file();
                json!({"ok": true, "version": self.version, "buffer": self.buffer})
            }
            _ => json!({"ok": false, "error": format!("unknown cmd: {cmd}")}),
        }
    }

    fn apply_buffered_key(&mut self, key: &str) {
        if key == "Escape" {
            self.buffer.clear();
            self.submit_pending = false;
            self.visible = false;
            self.write_buffer_file();
            return;
        }
        if key == "Backspace" {
            self.buffer.pop();
            self.version += 1;
        } else if key == "Return" {
            self.submit_pending = true;
            self.version += 1;
        } else if key.chars().count() == 1 {
            let ch = key.chars().next().unwrap();
            if ch.is_alphanumeric() || " -.".contains(ch) {
                self.buffer.push(ch);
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
    let mut state = DaemonState {
        buffer_path: crate::paths::buffer_path(),
        ..Default::default()
    };
    for conn in listener.incoming() {
        let conn = match conn {
            Ok(c) => c,
            Err(e) => {
                eprintln!("warning: accept failed: {e}");
                continue;
            }
        };
        if let Err(e) = handle_conn(conn, &mut state) {
            eprintln!("warning: ipc error: {e}");
        }
    }
    let _ = std::fs::remove_file(socket);
    Ok(())
}

fn handle_conn(mut conn: UnixStream, state: &mut DaemonState) -> Result<(), String> {
    let mut reader = BufReader::new(conn.try_clone().map_err(|e| e.to_string())?);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let msg: Value = serde_json::from_str(line.trim()).unwrap_or_else(|_| json!({}));
    let resp = state.handle(&msg);
    let out = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
    conn.write_all(out.as_bytes())
        .and_then(|_| conn.write_all(b"\n"))
        .and_then(|_| conn.flush())
        .map_err(|e| e.to_string())?;
    // log basic command for manual observation
    let cmd = msg.get("cmd").and_then(Value::as_str).unwrap_or("");
    eprintln!(
        "ipc cmd={} visible={} version={} buffer={:?}",
        cmd, state.visible, state.version, state.buffer
    );
    Ok(())
}
