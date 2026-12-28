//! Filesystem locations shared by the daemon and CLI.
//!
//! The data root (config, colorschemes, ui) comes from `NEO_SCOPE_DIR` when
//! set. For development runs from the repository root, `./assets` is used
//! when it holds a `config.json`.

use std::path::PathBuf;

/// The data root holding `config.json` (and later colorschemes/plugins/ui).
pub fn base_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("NEO_SCOPE_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if PathBuf::from("assets/config.json").exists() {
        return PathBuf::from("assets");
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

/// Directory holding builtin colorscheme JSON files.
pub fn schemes_dir() -> PathBuf {
    base_dir().join("colorschemes")
}

/// Path to KDE's `kdeglobals` file. `NEO_SCOPE_KDEGLOBALS_PATH` overrides
/// it for manual checks against temp files (the Python app has no such
/// override; production reads the real file).
pub fn kdeglobals_path() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_KDEGLOBALS_PATH") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".config/kdeglobals"),
        None => PathBuf::from(".config/kdeglobals"),
    }
}

/// Bundled extras/plugins directory (`./extras/` in dev layout).
/// `NEO_SCOPE_EXTRAS_DIR` overrides for manual checks.
pub fn extras_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_EXTRAS_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let cwd = PathBuf::from("extras");
    if cwd.is_dir() {
        return cwd;
    }
    base_dir().join("extras")
}

/// User plugins directory (`~/.config/neoscope/plugins/`).
/// `NEO_SCOPE_USER_PLUGINS_DIR` overrides for manual checks.
pub fn user_plugins_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_USER_PLUGINS_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".config/neoscope/plugins"),
        None => PathBuf::from(".config/neoscope/plugins"),
    }
}

/// Runtime dir for sockets/buffer files.
pub fn runtime_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_RUNTIME_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(path) = std::env::var("XDG_RUNTIME_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    std::env::temp_dir()
}

/// IPC socket path for the Rust rewrite (separate from live Python socket).
pub fn socket_path() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_SOCKET") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    runtime_dir().join("neoscope-rs.sock")
}

/// Buffer file path for the Rust rewrite.
pub fn buffer_path() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_BUFFER_PATH") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    runtime_dir().join("neoscope-rs-buffer")
}
