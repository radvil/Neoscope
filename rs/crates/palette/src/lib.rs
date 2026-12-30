//! Shared colorscheme registry and system palette reader (`kdeglobals`).
//!
//! Used by both `neoscope-core` and `neoscope-plugin-theme` so plugins never
//! need to depend on `neoscope-core`.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

/// A theme palette: the seven screen fields plus any extra keys preserved
/// from the source JSON (plugin themes carry more, e.g. wallpapers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// Palette/theme name.
    pub name: String,
    /// Background color (`#rrggbb`).
    pub bg: String,
    /// Surface color (`#rrggbb`).
    pub surface: String,
    /// Foreground/text color (`#rrggbb`).
    pub fg: String,
    /// Muted/secondary text color (`#rrggbb`).
    pub muted: String,
    /// Accent color (`#rrggbb`).
    pub accent: String,
    /// Border color (`#rrggbb`).
    pub border: String,
    /// Extra keys preserved verbatim.
    pub extra: Map<String, Value>,
}

/// The built-in fallback palette (`DEFAULT_PALETTE` in `paths.py`).
pub fn default_palette() -> Palette {
    Palette {
        name: "system".to_string(),
        bg: "#1e1e2e".to_string(),
        surface: "#2a2b3d".to_string(),
        fg: "#cdd6f4".to_string(),
        muted: "#7f849c".to_string(),
        accent: "#89b4fa".to_string(),
        border: "#45475a".to_string(),
        extra: Map::new(),
    }
}

impl Palette {
    /// Build a [`Palette`] from a JSON object, falling back to `default_palette()`
    /// for any missing or empty field.
    pub fn from_object(map: &Map<String, Value>, fallback_name: &str) -> Self {
        let defaults = default_palette();
        let field = |key: &str, fallback: &str| {
            map.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback)
                .to_string()
        };
        let known = ["name", "bg", "surface", "fg", "muted", "accent", "border"];
        Self {
            name: field("name", fallback_name),
            bg: field("bg", &defaults.bg),
            surface: field("surface", &defaults.surface),
            fg: field("fg", &defaults.fg),
            muted: field("muted", &defaults.muted),
            accent: field("accent", &defaults.accent),
            border: field("border", &defaults.border),
            extra: map
                .iter()
                .filter(|(k, _)| !known.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

/// Load builtin colorschemes from `dir` (`*.json`, keyed by lowercase file
/// stem). Missing directory yields an empty registry; broken or
/// non-object files are skipped with a warning, as in Python.
pub fn load_builtin_themes(dir: &Path) -> BTreeMap<String, Palette> {
    let mut themes = BTreeMap::new();
    if !dir.exists() {
        return themes;
    }
    let mut files: Vec<_> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect(),
        Err(err) => {
            eprintln!(
                "warning: cannot list colorschemes in {}: {err}",
                dir.display()
            );
            return themes;
        }
    };
    files.sort();
    for path in files {
        let key = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if key.is_empty() {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("warning: skipping colorscheme {}: {err}", path.display());
                continue;
            }
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => {
                themes.insert(key.clone(), Palette::from_object(&map, &key));
            }
            Ok(_) => eprintln!(
                "warning: skipping colorscheme {}: expected JSON object",
                path.display()
            ),
            Err(err) => eprintln!("warning: skipping colorscheme {}: {err}", path.display()),
        }
    }
    themes
}

/// Discover data-only theme packs from subdirectories of `plugins_dir`
/// (`<plugins_dir>/<id>/plugin.json` with `enabled != false`, `api == 4`,
/// and a `theme` or `themes` object/array).
pub fn discover_theme_packs_in_dir(plugins_dir: &Path, themes: &mut BTreeMap<String, Palette>) {
    let Ok(entries) = std::fs::read_dir(plugins_dir) else {
        return;
    };
    let mut subdirs: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();

    for dir in subdirs {
        let manifest_path = dir.join("plugin.json");
        let Ok(text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(Value::Object(raw)) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if raw.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        if raw.get("api").and_then(Value::as_u64) != Some(4) {
            continue;
        }
        let plugin_id = raw
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                dir.file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
        let Some(packs) = raw.get("themes").and_then(Value::as_array) else {
            continue;
        };
        for pack in packs {
            let Some(name) = pack.get("name").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            let key = name.to_lowercase();
            if key.is_empty() {
                continue;
            }
            let Some(colors) = pack.get("palette").and_then(Value::as_object) else {
                continue;
            };
            let mut p = Palette::from_object(colors, name);
            p.extra
                .insert("sourcePlugin".to_string(), Value::String(plugin_id.clone()));
            if let Some(wp) = pack.get("wallpaper").cloned() {
                p.extra.insert("wallpaper".to_string(), wp);
            }
            if let Some(se) = pack.get("sideEffects").cloned() {
                p.extra.insert("sideEffects".to_string(), se);
            }
            themes.insert(key, p);
        }
    }
}

/// Read the system palette from a `kdeglobals` file, mapping
/// `Colors:Window/View/Selection` onto palette fields with per-field
/// defaults. A missing/unreadable file yields [`default_palette`].
pub fn read_kde_palette(path: &Path) -> Palette {
    let mut pal = default_palette();
    if !path.exists() {
        return pal;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!(
                "warning: failed to read {}, using default palette: {err}",
                path.display()
            );
            return pal;
        }
    };
    let entries = parse_ini(&text);

    let scheme = get(&entries, "General", "ColorScheme")
        .or_else(|| get(&entries, "KDE", "ColorScheme"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("system");

    let win_bg = get(&entries, "Colors:Window", "BackgroundNormal");
    let win_fg = get(&entries, "Colors:Window", "ForegroundNormal");
    let view_bg = get(&entries, "Colors:View", "BackgroundNormal").or(win_bg);
    let sel_bg = get(&entries, "Colors:Selection", "BackgroundNormal");
    let inactive = get(&entries, "Colors:Window", "ForegroundInactive").or(win_fg);

    pal.name = scheme.to_string();
    pal.bg = rgb_to_hex(win_bg, &pal.bg.clone());
    pal.surface = rgb_to_hex(view_bg, &pal.surface.clone());
    pal.fg = rgb_to_hex(win_fg, &pal.fg.clone());
    pal.muted = rgb_to_hex(inactive, &pal.muted.clone());
    pal.accent = rgb_to_hex(sel_bg, &pal.accent.clone());
    pal.border = rgb_to_hex(sel_bg, &pal.border.clone());
    pal
}

/// Next colorscheme name when cycling by `delta` over `names` (sorted
/// registry keys), mirroring Python `cycleColorscheme`: an unknown
/// current name starts from index 0. Wraps around; `None` when empty.
pub fn cycle_colorscheme(names: &[String], current: &str, delta: i64) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let current = current.to_lowercase();
    let idx = names
        .iter()
        .position(|n| n.to_lowercase() == current)
        .map_or(0, |i| i as i64);
    let next = (idx + delta).rem_euclid(names.len() as i64);
    Some(names[next as usize].clone())
}

fn get<'a>(entries: &'a [(String, String, String)], section: &str, key: &str) -> Option<&'a str> {
    entries
        .iter()
        .rev()
        .find(|(s, k, _)| s == section && k == key)
        .map(|(_, _, v)| v.as_str())
}

/// Minimal INI reader for `kdeglobals` (sections in `[brackets]`,
/// `key=value` or `key:value` lines; later duplicates win).
fn parse_ini(text: &str) -> Vec<(String, String, String)> {
    let mut entries = Vec::new();
    let mut section = String::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = inner.trim().to_string();
            continue;
        }
        let Some(split) = line.find(['=', ':']) else {
            continue;
        };
        let (key, value) = line.split_at(split);
        let value = value[1..].trim();
        entries.push((section.clone(), key.trim().to_string(), value.to_string()));
    }
    entries
}

/// Convert an `"r,g,b"` triple to `#rrggbb`, range-checking each component
/// to 0..=255 (BUG-10). Invalid input yields `fallback` unchanged.
fn rgb_to_hex(value: Option<&str>, fallback: &str) -> String {
    let Some(value) = value else {
        return fallback.to_string();
    };
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return fallback.to_string();
    }
    let mut rgb = [0i64; 3];
    for (slot, part) in rgb.iter_mut().zip(&parts) {
        match part.parse::<i64>() {
            Ok(n @ 0..=255) => *slot = n,
            _ => return fallback.to_string(),
        }
    }
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}
