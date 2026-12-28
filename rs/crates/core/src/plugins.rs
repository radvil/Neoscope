//! Plugin manifest discovery and validation (protocol v4).
//!
//! Discovers plugin folders from the bundled extras dir then the user
//! plugins dir (user overrides same id). Validation is lenient but safe:
//! invalid/incompatible/disabled plugins are skipped with warnings and
//! never block other plugins.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::Config;

/// Supported manifest api version for the Rust rewrite.
pub const PLUGIN_API: i64 = 4;

/// Where a plugin was discovered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginSource {
    /// Shipped with Neoscope (`./extras/`).
    Bundled,
    /// User override/install (`~/.config/neoscope/plugins/`).
    User,
}

impl PluginSource {
    /// Stable label for display/manual checks.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::User => "user",
        }
    }
}

/// A validated plugin manifest discovered on disk.
#[derive(Debug, Clone)]
pub struct PluginManifest {
    /// Plugin id (matches directory name).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Plugin version.
    pub version: String,
    /// Manifest-declared default enabled state.
    pub enabled: bool,
    /// Description.
    pub description: String,
    /// Icon name/path.
    pub icon: String,
    /// Search bar icon.
    pub search_bar_icon: String,
    /// `always` or `no_results`.
    pub show_when: String,
    /// Relative executable path for code plugins.
    pub exec: Option<String>,
    /// Slash-command prefixes this plugin handles (e.g. ["/yt ", "/youtube "]).
    pub command_prefixes: Vec<String>,
    /// Optional plugin id this plugin should come after (lazy.nvim-style).
    pub after: Option<String>,
    /// Raw manifest object (for later host/SDK wiring).
    pub raw: serde_json::Map<String, Value>,
}

/// A discovered plugin (manifest + location).
#[derive(Debug, Clone)]
pub struct DiscoveredPlugin {
    /// Validated manifest.
    pub manifest: PluginManifest,
    /// Plugin directory.
    pub dir: PathBuf,
    /// Discovery source.
    pub source: PluginSource,
}

/// A theme entry declared by a data-only theme-pack plugin manifest.
#[derive(Debug, Clone)]
pub struct ThemePackTheme {
    /// Plugin id that provides this theme.
    pub plugin_id: String,
    /// Theme name (used as colorscheme key).
    pub name: String,
    /// Raw color palette object (bg/surface/fg/muted/accent/border/...).
    pub colors: serde_json::Map<String, Value>,
    /// Optional wallpaper metadata (data only; execution is controlled by caller).
    pub wallpaper: Option<Value>,
    /// Optional side-effect metadata (wallpaper/nvim reload), data only.
    pub side_effects: Option<Value>,
}

/// Discover plugins using default dirs and config.
pub fn discover_plugins(cfg: &Config) -> Vec<DiscoveredPlugin> {
    discover_plugins_from(
        &crate::paths::extras_dir(),
        &crate::paths::user_plugins_dir(),
        cfg,
    )
}

/// Discover plugins from explicit dirs (bundled extras, then user plugins).
pub fn discover_plugins_from(
    extras_dir: &Path,
    user_dir: &Path,
    cfg: &Config,
) -> Vec<DiscoveredPlugin> {
    let mut found: BTreeMap<String, DiscoveredPlugin> = BTreeMap::new();

    for (base, source) in [
        (extras_dir, PluginSource::Bundled),
        (user_dir, PluginSource::User),
    ] {
        if !base.is_dir() {
            continue;
        }
        let mut manifests: Vec<PathBuf> = match std::fs::read_dir(base) {
            Ok(rd) => rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .map(|p| p.join("plugin.json"))
                .filter(|p| p.is_file())
                .collect(),
            Err(err) => {
                eprintln!(
                    "warning: failed to read plugins dir {}: {err}",
                    base.display()
                );
                continue;
            }
        };
        manifests.sort();

        for manifest_path in manifests {
            let Some(plugin_dir) = manifest_path.parent() else {
                continue;
            };
            let Some(dir_name) = plugin_dir.file_name().and_then(|n| n.to_str()) else {
                eprintln!(
                    "warning: skipping plugin {}: invalid directory name",
                    plugin_dir.display()
                );
                continue;
            };

            let manifest = match load_manifest(&manifest_path, dir_name) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!(
                        "warning: skipping plugin {}: {err}",
                        manifest_path.display()
                    );
                    continue;
                }
            };

            let enabled = plugin_enabled(cfg, &manifest);
            // This manifest is authoritative for its id (user dir comes
            // second): a disabled user override must hide a bundled one.
            if !enabled {
                found.remove(&manifest.id);
                continue;
            }

            // User dir comes second and overrides bundled same-id.
            found.insert(
                manifest.id.clone(),
                DiscoveredPlugin {
                    manifest,
                    dir: plugin_dir.to_path_buf(),
                    source,
                },
            );
        }
    }

    found.into_values().collect()
}

/// Discover data-only theme pack entries from enabled plugin manifests.
pub fn discover_theme_packs(cfg: &Config) -> Vec<ThemePackTheme> {
    discover_theme_packs_from(
        &crate::paths::extras_dir(),
        &crate::paths::user_plugins_dir(),
        cfg,
    )
}

/// Discover data-only theme pack entries from explicit plugin dirs.
pub fn discover_theme_packs_from(
    extras_dir: &Path,
    user_dir: &Path,
    cfg: &Config,
) -> Vec<ThemePackTheme> {
    let plugins = discover_plugins_from(extras_dir, user_dir, cfg);
    let mut out = Vec::new();
    for p in plugins {
        let Some(themes) = p.manifest.raw.get("themes").and_then(Value::as_array) else {
            continue;
        };
        for entry in themes {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let Some(name) = obj.get("name").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let colors = obj
                .get("palette")
                .or_else(|| obj.get("colors"))
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_else(serde_json::Map::new);
            if colors.is_empty() {
                continue;
            }
            let wallpaper = obj.get("wallpaper").cloned().filter(|v| !v.is_null());
            let side_effects = obj.get("sideEffects").cloned().filter(|v| !v.is_null());
            out.push(ThemePackTheme {
                plugin_id: p.manifest.id.clone(),
                name: name.to_string(),
                colors,
                wallpaper,
                side_effects,
            });
        }
    }
    out
}

fn plugin_enabled(cfg: &Config, manifest: &PluginManifest) -> bool {
    if let Some(section) = cfg.plugins.get(&manifest.id) {
        if let Some(obj) = section.as_object() {
            if let Some(enabled) = obj.get("enabled") {
                return python_truthy(enabled);
            }
        }
    }
    manifest.enabled
}

fn python_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().unwrap_or(1) != 0 || n.as_f64().unwrap_or(1.0) != 0.0,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn load_manifest(path: &Path, dir_name: &str) -> Result<PluginManifest, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let obj = value
        .as_object()
        .ok_or_else(|| "manifest is not a JSON object".to_string())?;

    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing string 'id'".to_string())?;
    if id != dir_name {
        return Err(format!(
            "manifest id {id:?} does not match directory name {dir_name:?}"
        ));
    }

    let api = obj.get("api").and_then(Value::as_i64).unwrap_or(1);
    if api != PLUGIN_API {
        return Err(format!("unsupported api {api} (supported: {PLUGIN_API})"));
    }

    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("0.0.0")
        .to_string();
    let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let icon = obj
        .get("icon")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let search_bar_icon = obj
        .get("searchBarIcon")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let show_when = obj
        .get("showWhen")
        .and_then(Value::as_str)
        .unwrap_or("always")
        .to_string();
    let exec = obj
        .get("exec")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let command_prefixes = obj
        .get("commandPrefixes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let after = obj
        .get("after")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    Ok(PluginManifest {
        id: id.to_string(),
        name,
        version,
        enabled,
        description,
        icon,
        search_bar_icon,
        show_when,
        exec,
        command_prefixes,
        after,
        raw: obj.clone(),
    })
}

/// Order plugins for normal (non-slash) search.
///
/// Default: non-slash plugins first, then slash-command plugins; stable within groups.
/// Manifest `after` means this plugin's results come after the named target plugin.
/// Applied as a stable constraint pass; unknown targets/cycles are ignored safely.
pub fn order_for_normal_search(plugins: &[DiscoveredPlugin]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..plugins.len()).collect();
    // Stable group partition: non-slash (0) then slash-command (1).
    order.sort_by_key(|&i| {
        if plugins[i].manifest.command_prefixes.is_empty() {
            0usize
        } else {
            1usize
        }
    });

    let n = order.len();
    for _ in 0..(n * n) {
        let mut changed = false;
        let mut moved: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        let mut i = 0;
        while i < order.len() {
            let idx = order[i];
            let Some(after) = plugins[idx]
                .manifest
                .after
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                i += 1;
                continue;
            };
            let Some(target_pos) = order.iter().position(|&j| plugins[j].manifest.id == after)
            else {
                i += 1;
                continue;
            };
            if i < target_pos {
                // Avoid oscillation on cyclic `after` constraints.
                if !moved.insert(idx) {
                    i += 1;
                    continue;
                }
                let item = order.remove(i);
                // target_pos shifted left by 1 after removal when i < target_pos
                let insert_at = target_pos; // after target original pos minus 1 removal => target_pos-1, then +1 for "after"
                order.insert(insert_at, item);
                changed = true;
                // continue without incrementing i (new item at i)
            } else {
                i += 1;
            }
        }
        // `blocked_cycle` means this pass hit an oscillation; continue to next
        // bounded pass so legitimate multi-step chains can still settle.
        if !changed {
            break;
        }
    }
    order
}
