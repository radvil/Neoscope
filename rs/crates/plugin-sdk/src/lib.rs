#![deny(missing_docs)]

//! Shared plugin protocol types/helpers for the Rust rewrite of Neoscope.
//!
//! Protocol v4: JSONL request/response envelopes over stdio (see
//! `docs/rewrite/plugin-protocol.md`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
