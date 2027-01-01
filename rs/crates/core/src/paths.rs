//! Filesystem locations shared by the daemon and CLI.
//!
//! The bundled data root (colorschemes, ui) comes from `NEO_SCOPE_DIR` when
//! set. For development runs from the repository root, `./assets` is used
//! when it holds a `config.json`. User settings live in
//! `~/.config/neoscope/config.json` (never a data folder).

use std::path::PathBuf;

/// Bundled data root holding colorschemes/ui (and dev default config asset).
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
    let system = PathBuf::from("/usr/share/neoscope");
    if system.join("config.json").exists() {
        return system;
    }
    PathBuf::from(".")
}

/// Directory for user settings (`~/.config/neoscope` by default).
/// `NEO_SCOPE_CONFIG_DIR` overrides for tests/manual checks.
pub fn user_config_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_CONFIG_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("neoscope");
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".config/neoscope"),
        None => PathBuf::from(".config/neoscope"),
    }
}

/// User settings path (`~/.config/neoscope/config.json`). Never a data folder.
pub fn config_path() -> PathBuf {
    user_config_dir().join("config.json")
}

/// Legacy config locations to migrate from when user config is missing.
/// Never includes the current user config path or bundled dev assets.
pub fn legacy_config_candidates() -> Vec<PathBuf> {
    let target = config_path();
    let mut out: Vec<PathBuf> = Vec::new();

    // Old installed data-folder location.
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    if let Some(data) = xdg_data {
        out.push(data.join("neoscope/config.json"));
    }

    // Old base_dir location (installed/runtime data root), but not bundled dev assets.
    let base = base_dir();
    let is_bundled_dev =
        base == std::path::Path::new("assets") || base == std::path::Path::new("src");
    if !is_bundled_dev {
        let candidate = base.join("config.json");
        if candidate != target {
            out.push(candidate);
        }
    }

    out.retain(|p| p != &target);
    out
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

/// Builtin plugins shipped with Neoscope (`./builtin/` in dev layout).
/// `NEO_SCOPE_BUILTIN_DIR` overrides for manual checks.
pub fn builtin_dir() -> PathBuf {
    if let Ok(path) = std::env::var("NEO_SCOPE_BUILTIN_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let cwd = PathBuf::from("builtin");
    if cwd.is_dir() {
        return cwd;
    }
    let from_base = base_dir().join("builtin");
    if from_base.is_dir() {
        return from_base;
    }
    let system = PathBuf::from("/usr/share/neoscope/builtin");
    if system.is_dir() {
        return system;
    }
    from_base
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
    let from_base = base_dir().join("extras");
    if from_base.is_dir() {
        return from_base;
    }
    let system = PathBuf::from("/usr/share/neoscope/extras");
    if system.is_dir() {
        return system;
    }
    from_base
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
