#![deny(missing_docs)]

//! Shared core library for the Rust rewrite of Neoscope.
//!
//! Skeleton only (P0-T01): no behaviour yet. Settings, colors and app
//! indexing land in later phases (see `docs/rewrite/Roadmap.md`).

/// Display/program name shared by the daemon and CLI.
pub const PROGRAM_NAME: &str = "neoscope";
