//! Filesystem locations shared by the daemon and CLI.
//!
//! Mirrors `src/backend/paths.py`: the data root (config, colorschemes,
//! plugins, ui) comes from `NEO_SCOPE_DIR` when set. For development runs
//! from the repository root, `./src` is used when it holds a `config.json`;
//! production defaults are revisited at switch-over (P9).

use std::path::PathBuf;

/// The data root holding `config.json` (and later colorschemes/plugins/ui).
pub fn base_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("NEO_SCOPE_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if PathBuf::from("src/config.json").exists() {
        return PathBuf::from("src");
    }
    PathBuf::from(".")
}

/// Path to the user `config.json` under [`base_dir`].
pub fn config_path() -> PathBuf {
    base_dir().join("config.json")
}
