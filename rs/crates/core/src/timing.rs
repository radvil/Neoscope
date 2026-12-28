//! Opt-in timing logs, gated by the `NEO_SCOPE_DEBUG_TIMING` env var
//! (`1`/`true`/`yes`, case-insensitive). Off by default: `enabled()` is
//! a cached check and `log_line` emits nothing when disabled.

/// Whether timing logs are enabled (env read once per process).
pub fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        matches!(
            std::env::var("NEO_SCOPE_DEBUG_TIMING")
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Ok("1") | Ok("true") | Ok("yes")
        )
    })
}

/// Emit one `[timing] …` line to stderr, only when enabled.
pub fn log_line(message: String) {
    if enabled() {
        eprintln!("[timing] {message}");
    }
}
