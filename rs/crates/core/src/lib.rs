#![deny(missing_docs)]

//! Shared core library for the Rust rewrite of Neoscope.
//!
//! Settings loading lands in P2 (mirroring `src/backend/config.py`);
//! colors and app indexing follow in later phases (see
//! `docs/rewrite/Roadmap.md`).

/// User settings (`config.json`) loading.
pub mod config;
/// Shared filesystem locations.
pub mod paths;

/// Display/program name shared by the daemon and CLI.
pub const PROGRAM_NAME: &str = "neoscope";
