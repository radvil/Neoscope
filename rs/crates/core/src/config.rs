//! `config.json` loading with defaults and fallbacks.
//!
//! A missing, unreadable
//! or non-object config yields defaults (with a warning where Python logs
//! one); individual bad values are coerced, clamped or replaced so a
//! hand-edited config cannot crash the daemon. Unknown keys are preserved
//! in [`Config::extra`] for later safe saving.

use std::path::Path;

use serde_json::{Map, Value};

/// Where the search box sits on screen (`searchPosition` setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchPosition {
    /// Top of the screen.
    Top,
    /// Center of the screen (default).
    Center,
    /// Bottom of the screen.
    Bottom,
}

impl SearchPosition {
    /// The `config.json` string for this position.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
        }
    }

    /// One step down (`top` → `center` → `bottom`); clamps at the edge
    /// (no wrap, per the live-toggle spec).
    pub fn next(self) -> Self {
        match self {
            Self::Top => Self::Center,
            Self::Center | Self::Bottom => Self::Bottom,
        }
    }

    /// One step up; clamps at `top` (no wrap).
    pub fn prev(self) -> Self {
        match self {
            Self::Bottom => Self::Center,
            Self::Center | Self::Top => Self::Top,
        }
    }

    /// Parse a position string; anything unknown means `center`.
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            _ => Self::Center,
        }
    }
}

/// Loaded user settings.
#[derive(Debug, Clone)]
pub struct Config {
    /// Active colorscheme name (`colorscheme`, default `"auto"`).
    /// `"auto"` follows the system/KDE colorscheme.
    pub colorscheme: String,
    /// Preview the highlighted theme while navigating theme results (`colorschemeLivePreview`, default `true`).
    pub colorscheme_live_preview: bool,
    /// Unflushed buffer timeout in ms (`bufferTimeoutMs`, default 2000, min 0).
    pub buffer_timeout_ms: i64,
    /// Search debounce in ms (`searchDebounceMs`, default 180, min 0; 0 disables).
    pub search_debounce_ms: i64,
    /// Maximum app results (`maxResults`, default 12, min 1).
    pub max_results: i64,
    /// Visible rows, clamped to 1..=20 (`maxVisibleRows`); `None` when the
    /// key is absent or invalid, matching the Python loader.
    pub max_visible_rows: Option<i64>,
    /// Search box position (`searchPosition`, default `center`).
    pub search_position: SearchPosition,
    /// Live position-toggle key, move down (`searchPositionCycleDown`, default `"Ctrl+J"`).
    pub search_position_cycle_down: String,
    /// Live position-toggle key, move up (`searchPositionCycleUp`, default `"Ctrl+K"`).
    pub search_position_cycle_up: String,
    /// Animate live position changes (`animateSearchPosition`, default `false`).
    pub animate_search_position: bool,
    /// Enable UI open/results animations (`animateSearch`, default `false`).
    pub animate_search: bool,
    /// Hide cursor when launcher is shown (`hideCursorOnShow`, default `true`).
    /// Cursor reappears on mouse movement.
    pub hide_cursor_on_show: bool,
    /// Focus an existing app window instead of launching a new instance
    /// (`focusExistingWindow`, default `true`). Also drives the `Active`
    /// badge and the window-title subtitle on app rows.
    pub focus_existing_window: bool,
    /// EXPERIMENTAL: allow Alt+N in the panel to open an app on virtual
    /// desktop N via KWin's `Window to Desktop N` shortcut (brief focus
    /// grab after the panel closes). Default `true`; set `false` to
    /// disable Alt+N handling and desktop prefetch entirely.
    pub open_app_on_desktop: bool,
    /// Exit the GUI process after being hidden for `respawnTimeoutMs` (`suicideOnIdle`, default `false`).
    pub suicide_on_idle: bool,
    /// Idle duration in ms before exiting the hidden GUI (`respawnTimeoutMs`, default 30000, min 1000).
    pub respawn_timeout_ms: i64,
    /// Per-plugin settings (`plugins` object, default empty).
    pub plugins: Map<String, Value>,
    /// Unknown top-level keys, preserved verbatim for later safe saving.
    pub extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            colorscheme: "auto".to_string(),
            colorscheme_live_preview: true,
            buffer_timeout_ms: 2000,
            search_debounce_ms: 180,
            max_results: 12,
            max_visible_rows: None,
            search_position: SearchPosition::Center,
            search_position_cycle_down: "Ctrl+J".to_string(),
            search_position_cycle_up: "Ctrl+K".to_string(),
            animate_search_position: false,
            animate_search: false,
            hide_cursor_on_show: true,
            focus_existing_window: true,
            open_app_on_desktop: true,
            suicide_on_idle: false,
            respawn_timeout_ms: 30_000,
            plugins: Map::new(),
            extra: Map::new(),
        }
    }
}

impl Config {
    /// Load the config from [`crate::paths::config_path`].
    pub fn load() -> Self {
        Self::load_from(&crate::paths::config_path())
    }

    /// True when `colorscheme` is `"auto"` (follow system/KDE palette).
    pub fn is_auto_colorscheme(&self) -> bool {
        self.colorscheme.eq_ignore_ascii_case("auto")
    }

    /// Load the config from `path`, falling back to defaults as Python does.
    pub fn load_from(path: &Path) -> Self {
        if let Err(err) = migrate_legacy_config(path) {
            eprintln!("warning: config migration failed: {err}");
        }
        let mut cfg = Self::default();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return cfg,
            Err(err) => {
                eprintln!("warning: failed to load config {}: {err}", path.display());
                return cfg;
            }
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => cfg.apply(map),
            Ok(_) => eprintln!("warning: ignoring {}: expected JSON object", path.display()),
            Err(err) => eprintln!("warning: failed to load config {}: {err}", path.display()),
        }
        cfg
    }

    fn apply(&mut self, map: Map<String, Value>) {
        for (key, value) in map {
            match key.as_str() {
                "colorscheme" => {
                    if let Some(name) = value.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        self.colorscheme = name.to_string();
                    }
                }
                "colorschemeLivePreview" => {
                    self.colorscheme_live_preview = python_truthy(&value);
                }
                "bufferTimeoutMs" => {
                    self.buffer_timeout_ms = coerce_int_or(&value, 2000, "bufferTimeoutMs")
                        .clamp(0, crate::ipc::MAX_BUFFER_TIMEOUT_MS as i64);
                }
                "searchDebounceMs" => {
                    self.search_debounce_ms = coerce_int_or(&value, 180, "searchDebounceMs").max(0);
                }
                "maxResults" => {
                    self.max_results = coerce_int_or(&value, 12, "maxResults").max(1);
                }
                "maxVisibleRows" => match coerce_int(&value) {
                    Some(n) => self.max_visible_rows = Some(n.clamp(1, 20)),
                    None => {
                        eprintln!("warning: invalid maxVisibleRows in config, ignoring");
                        self.max_visible_rows = None;
                    }
                },
                "searchPosition" => {
                    self.search_position = match value.as_str() {
                        Some(s) => SearchPosition::parse(s),
                        None => SearchPosition::Center,
                    };
                }
                "searchPositionCycleDown" => {
                    if let Some(s) = value.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        self.search_position_cycle_down = s.to_string();
                    }
                }
                "searchPositionCycleUp" => {
                    if let Some(s) = value.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        self.search_position_cycle_up = s.to_string();
                    }
                }
                "animateSearchPosition" => {
                    self.animate_search_position = python_truthy(&value);
                }
                "animateSearch" => {
                    self.animate_search = python_truthy(&value);
                }
                "hideCursorOnShow" => {
                    self.hide_cursor_on_show = python_truthy(&value);
                }
                "focusExistingWindow" => {
                    self.focus_existing_window = python_truthy(&value);
                }
                "openAppOnDesktop" => {
                    self.open_app_on_desktop = python_truthy(&value);
                }
                "suicideOnIdle" => {
                    self.suicide_on_idle = python_truthy(&value);
                }
                "respawnTimeoutMs" => {
                    self.respawn_timeout_ms =
                        coerce_int_or(&value, 30_000, "respawnTimeoutMs").max(1000);
                }
                "plugins" => {
                    if let Value::Object(plugins) = value {
                        self.plugins = plugins;
                    }
                }
                _ => {
                    self.extra.insert(key, value);
                }
            }
        }
    }
}

/// Python `bool(value)` truthiness for JSON values.
pub(crate) fn python_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Python `int(value)` coercion: JSON numbers truncate, integer strings
/// parse, booleans are 1/0; anything else is invalid.
fn coerce_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

fn coerce_int_or(value: &Value, default: i64, name: &str) -> i64 {
    match coerce_int(value) {
        Some(n) => n,
        None => {
            eprintln!("warning: invalid {name} in config, using default {default}");
            default
        }
    }
}

/// Migrate a legacy data-folder config into `path` (user config) when `path`
/// is missing. Never overwrites an existing user config.
pub fn migrate_legacy_config(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    for legacy in crate::paths::legacy_config_candidates() {
        if legacy == path || !legacy.is_file() {
            continue;
        }
        let bytes = match std::fs::read(&legacy) {
            Ok(b) => b,
            Err(e) => {
                eprintln!(
                    "warning: cannot read legacy config {}: {e}",
                    legacy.display()
                );
                continue;
            }
        };
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
        }
        // Never overwrite if target appeared meanwhile.
        if path.exists() {
            return Ok(());
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let tmp_name = format!(".config-migrate-{}-{nanos}.tmp", std::process::id());
        let tmp = match path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(parent) => parent.join(&tmp_name),
            None => std::path::PathBuf::from(&tmp_name),
        };
        std::fs::write(&tmp, &bytes)
            .map_err(|e| format!("cannot migrate {}: {e}", legacy.display()))?;
        if path.exists() {
            let _ = std::fs::remove_file(&tmp);
            return Ok(());
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("cannot migrate {}: {e}", legacy.display()));
        }
        eprintln!(
            "migrated config: {} -> {}",
            legacy.display(),
            path.display()
        );
        return Ok(());
    }
    Ok(())
}

/// Load the user's own `config.json` object verbatim (only keys actually
/// in the file). Missing file yields an empty map; an existing but
/// unreadable/non-object file is an error so callers never clobber it.
pub fn load_user_map(path: &Path) -> Result<Map<String, Value>, String> {
    migrate_legacy_config(path)?;
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Ok(map),
            Ok(_) => Err(format!("{}: expected JSON object", path.display())),
            Err(err) => Err(format!("{}: {err}", path.display())),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

/// Save user settings atomically: write a temp file in the same directory
/// and rename it over `path` (mirrors Python `save_config`, so a crash
/// mid-write cannot corrupt `config.json`). Only the given map is written
/// — defaults are never injected (BUG-04).
pub fn save_user_map(path: &Path, map: &Map<String, Value>) -> Result<(), String> {
    // Preserve legacy settings before first write to the new user config path.
    migrate_legacy_config(path)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    let tmp_name = format!(".config-{}-{nanos}.tmp", std::process::id());
    let tmp_path = dir.map_or_else(
        || std::path::PathBuf::from(&tmp_name),
        |d| d.join(&tmp_name),
    );

    let body = serde_json::to_string_pretty(&Value::Object(map.clone()))
        .map_err(|e| format!("cannot serialize config: {e}"))?;
    let write_result = std::fs::write(&tmp_path, format!("{body}\n"))
        .and_then(|()| std::fs::rename(&tmp_path, path));
    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("cannot save config {}: {err}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_position_cycle_clamps_without_wrapping() {
        assert_eq!(SearchPosition::Top.next(), SearchPosition::Center);
        assert_eq!(SearchPosition::Center.next(), SearchPosition::Bottom);
        assert_eq!(SearchPosition::Bottom.next(), SearchPosition::Bottom);
        assert_eq!(SearchPosition::Bottom.prev(), SearchPosition::Center);
        assert_eq!(SearchPosition::Center.prev(), SearchPosition::Top);
        assert_eq!(SearchPosition::Top.prev(), SearchPosition::Top);
    }

    #[test]
    fn position_cycle_keys_and_animation_parse() {
        let cfg = Config::default();
        assert_eq!(cfg.search_position_cycle_down, "Ctrl+J");
        assert_eq!(cfg.search_position_cycle_up, "Ctrl+K");
        assert!(!cfg.animate_search_position);
        let mut cfg = Config::default();
        let mut map = Map::new();
        map.insert("searchPositionCycleDown".into(), json!("Ctrl+N"));
        map.insert("searchPositionCycleUp".into(), json!("Ctrl+P"));
        map.insert("animateSearchPosition".into(), json!(true));
        map.insert("searchPosition".into(), json!("bottom"));
        cfg.apply(map);
        assert_eq!(cfg.search_position_cycle_down, "Ctrl+N");
        assert_eq!(cfg.search_position_cycle_up, "Ctrl+P");
        assert!(cfg.animate_search_position);
        assert_eq!(cfg.search_position, SearchPosition::Bottom);
    }

    #[test]
    fn open_app_on_desktop_defaults_true_and_parses_false() {
        assert!(Config::default().open_app_on_desktop);
        let mut cfg = Config::default();
        let mut map = Map::new();
        map.insert("openAppOnDesktop".to_string(), json!(false));
        cfg.apply(map);
        assert!(!cfg.open_app_on_desktop);
    }

    #[test]
    fn focus_existing_window_defaults_true_and_parses_false() {
        assert!(Config::default().focus_existing_window);
        let mut cfg = Config::default();
        let mut map = Map::new();
        map.insert("focusExistingWindow".to_string(), json!(false));
        cfg.apply(map);
        assert!(!cfg.focus_existing_window);
    }
}
