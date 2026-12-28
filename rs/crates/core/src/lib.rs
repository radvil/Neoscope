#![deny(missing_docs)]

//! Shared core library for Neoscope.
//!
//! Provides config/colors, desktop app indexing, plugin host, and IPC.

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
