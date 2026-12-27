#![deny(missing_docs)]

//! Shared core library for the Rust rewrite of Neoscope.
//!
//! Settings and colors land in P2 (mirroring `src/backend/config.py`,
//! `themes.py` and `palette.py`); app indexing follows in later phases
//! (see `docs/rewrite/Roadmap.md`).

/// User settings (`config.json`) loading.
pub mod config;
/// Colorschemes and the system palette from `kdeglobals`.
pub mod palette;
/// Shared filesystem locations.
pub mod paths;

/// Display/program name shared by the daemon and CLI.
pub const PROGRAM_NAME: &str = "neoscope";
