//! Client-side IPC request helper and bounded JSON-line reader.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

/// Maximum allowed bytes for a single JSON-line IPC request or response.
pub(super) const MAX_IPC_REQUEST_BYTES: usize = 1024 * 1024;

/// Read a single `\n`-terminated line up to `max_bytes`, failing on overflow.
pub(super) fn read_line_bounded<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<String> {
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
    let timeout = Some(Duration::from_secs(10));
    stream
        .set_read_timeout(timeout)
        .map_err(|e| format!("set read timeout failed: {e}"))?;
    stream
        .set_write_timeout(timeout)
        .map_err(|e| format!("set write timeout failed: {e}"))?;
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

/// Send one request marked for streaming replies (`"stream":true`, T9)
/// and invoke `on_line` for each response line as it arrives, until the
/// daemon closes the connection after the final line. Returns the last
/// line received. A legacy single-reply daemon yields exactly one line.
pub fn send_request_streaming(
    socket: &Path,
    msg: &Value,
    on_line: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot connect to {}: {e}", socket.display()))?;
    let timeout = Some(Duration::from_secs(10));
    stream
        .set_read_timeout(timeout)
        .map_err(|e| format!("set read timeout failed: {e}"))?;
    stream
        .set_write_timeout(timeout)
        .map_err(|e| format!("set write timeout failed: {e}"))?;
    let line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("write failed: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut last = String::new();
    loop {
        let resp_line = read_line_bounded(&mut reader, MAX_IPC_REQUEST_BYTES)
            .map_err(|e| format!("read failed: {e}"))?;
        let trimmed = resp_line.trim();
        if trimmed.is_empty() {
            break;
        }
        last = trimmed.to_string();
        on_line(trimmed);
    }
    if last.is_empty() {
        return Err("empty response".to_string());
    }
    Ok(last)
}
