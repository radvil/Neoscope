#![deny(missing_docs)]

//! Shared core library for the Rust rewrite of Neoscope.
//!
//! Settings and colors land in P2 (mirroring `src/backend/config.py`,
//! `themes.py` and `palette.py`); app indexing lands in P3 (mirroring
//! `src/backend/apps.py` with the Audit bug fixes).

/// XDG `.desktop` application index.
pub mod apps;
/// User settings (`config.json`) loading.
pub mod config;
/// Unix-socket IPC for daemon/CLI.
pub mod ipc;
/// Colorschemes and the system palette from `kdeglobals`.
pub mod palette;
/// Shared filesystem locations.
pub mod paths;
/// Plugin process host (JSONL protocol v4).
pub mod plugin_host;
/// Plugin manifest discovery/validation.
pub mod plugins;
/// Debug-gated timing logs (`NEO_SCOPE_DEBUG_TIMING`).
pub mod timing;

/// Display/program name shared by the daemon and CLI.
pub const PROGRAM_NAME: &str = "neoscope";
