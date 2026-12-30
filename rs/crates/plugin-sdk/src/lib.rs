#![deny(missing_docs)]

//! Shared plugin protocol types/helpers for the Rust rewrite of Neoscope.
//!
//! Protocol v4: JSONL request/response envelopes over stdio (see
//! `PROTOCOL.md` in this crate).

use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Plugin manifest API version (`"api"` field in `plugin.json`).
pub const API_VERSION: u32 = 4;

/// JSON-RPC-like request envelope (daemon -> plugin).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    /// Request id, unique per plugin process.
    pub id: u64,
    /// Method name (`init`, `search`, ...).
    pub method: String,
    /// Method params object/value.
    #[serde(default = "default_params")]
    pub params: Value,
}

/// JSON-RPC-like response envelope (plugin -> daemon).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Response {
    /// Matching request id.
    pub id: u64,
    /// Success result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// Error object for a failed request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RpcError {
    /// Machine-readable error code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
}

impl Response {
    /// Success response.
    pub fn ok(id: u64, result: Value) -> Self {
        Self {
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Error response.
    pub fn err(id: u64, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            id,
            result: None,
            error: Some(RpcError {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

/// Confirmation prompt returned by a plugin from `activate` when a second
/// confirmation press is required before executing the action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfirmPrompt {
    /// Human-readable message shown in the UI (e.g. `"Press Enter again to confirm"`).
    pub message: String,
    /// Opaque payload passed back to `activate` when the user confirms.
    pub payload: Value,
}

/// Core side effect requested by a plugin in its `activate` reply.
///
/// Core executes effects after releasing the plugin process so plugins never
/// call back into the daemon during `activate`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Effect {
    /// Clear plugin caches and reload desktop applications.
    ClearCache,
    /// Persist and apply the named colorscheme (`followSystem = false`),
    /// or re-enable `followSystem = true`.
    SetTheme {
        /// Colorscheme identifier (e.g. `"lovi-sophia"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// When `Some(true)`, enable `followSystem = true` instead of setting a scheme.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        follow_system: Option<bool>,
    },
}

impl Effect {
    /// Construct a `set_theme` effect for a named colorscheme.
    pub fn set_theme(name: impl Into<String>) -> Self {
        Self::SetTheme {
            name: Some(name.into()),
            follow_system: None,
        }
    }

    /// Construct a `set_theme` effect that enables `followSystem = true`.
    pub fn follow_system() -> Self {
        Self::SetTheme {
            name: None,
            follow_system: Some(true),
        }
    }
}

/// Structured reply returned by a plugin's `activate` handler.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ActivateReply {
    /// Optional boolean status for legacy/simple callers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    /// Optional confirmation prompt requiring a second activation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<ConfirmPrompt>,
    /// Optional list of core effects to run after the plugin is released.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
}

impl ActivateReply {
    /// Build a reply that asks the user to confirm before proceeding.
    pub fn confirm(message: impl Into<String>, payload: Value) -> Self {
        Self {
            ok: None,
            confirm: Some(ConfirmPrompt {
                message: message.into(),
                payload,
            }),
            effects: Vec::new(),
        }
    }

    /// Build a reply that requests one or more core effects.
    pub fn effects(effects: Vec<Effect>) -> Self {
        Self {
            ok: None,
            confirm: None,
            effects,
        }
    }

    /// Convert this reply into a JSON [`Value`] for [`Response::ok`].
    pub fn into_value(self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({}))
    }
}

fn default_params() -> Value {
    Value::Object(serde_json::Map::new())
}

/// Encode a message as a single JSON line.
pub fn encode_line<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string(value)?;
    s.push('\n');
    Ok(s)
}

/// Decode a single JSON line.
pub fn decode_line<T: for<'de> Deserialize<'de>>(line: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line)
}

/// Run the shared plugin JSONL stdio request/response loop.
pub fn run_plugin<F>(mut handler: F)
where
    F: FnMut(&Request) -> Response,
{
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match decode_line(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    json!({"id":0,"error":{"code":"bad_request","message":e.to_string()}})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        let resp = handler(&req);
        let out = match encode_line(&resp) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if stdout.write_all(out.as_bytes()).is_err() {
            break;
        }
        if stdout.flush().is_err() {
            break;
        }
        if req.method == "shutdown" {
            break;
        }
    }
}

/// Copy `text` to the clipboard using the first available system helper.
pub fn copy_to_clipboard(text: &str) -> bool {
    let mut tools: Vec<(&str, Vec<&str>)> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tools.push(("wl-copy", Vec::new()));
    }
    tools.push(("xclip", vec!["-selection", "clipboard"]));
    tools.push(("xsel", vec!["--clipboard", "--input"]));
    for (bin, args) in tools {
        let mut child = match Command::new(bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(mut stdin) = child.stdin.take() {
            if stdin.write_all(text.as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(_) => break false,
            }
        };
        if ok {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activate_reply_confirm_serializes_expected_shape() {
        let reply =
            ActivateReply::confirm("Press Enter again to confirm", json!({"id": "example"}));
        let val = reply.into_value();
        assert_eq!(
            val,
            json!({
                "confirm": {
                    "message": "Press Enter again to confirm",
                    "payload": {"id": "example"}
                }
            })
        );
    }

    #[test]
    fn activate_reply_effects_serializes_and_roundtrips() {
        let reply = ActivateReply::effects(vec![
            Effect::ClearCache,
            Effect::set_theme("lovi-sophia"),
            Effect::follow_system(),
        ]);
        let val = reply.clone().into_value();
        assert_eq!(
            val,
            json!({
                "effects": [
                    {"type": "clear_cache"},
                    {"type": "set_theme", "name": "lovi-sophia"},
                    {"type": "set_theme", "follow_system": true}
                ]
            })
        );
        let decoded: ActivateReply = serde_json::from_value(val).unwrap();
        assert_eq!(decoded, reply);
    }
}
