#![deny(missing_docs)]

//! Shared plugin code for the Rust rewrite of Neoscope.
//!
//! Skeleton only (P0-T01): the plugin protocol is finalised in P4
//! (see `docs/rewrite/Roadmap.md` section 5).

/// Plugin manifest API version (`"api"` field in `plugin.json`).
pub const API_VERSION: u32 = 4;
