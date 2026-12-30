//! Colorscheme registry and the system palette from KDE `kdeglobals`.

use std::collections::BTreeMap;

use serde_json::Value;

pub use neoscope_palette::{
    cycle_colorscheme, default_palette, load_builtin_themes, read_kde_palette, Palette,
};

/// Load the theme registry: builtin colorschemes plus data-only theme packs
/// discovered from plugin manifests (enabled, api v4). Theme pack entries
/// override same-name builtins (user/extras plugin discovery order applies).
pub fn load_theme_registry(cfg: &crate::config::Config) -> BTreeMap<String, Palette> {
    let plugins = crate::plugins::discover_plugins(cfg);
    load_theme_registry_with_plugins(cfg, &plugins)
}

/// Build the theme registry from already-discovered plugins, avoiding a
/// second plugin discovery pass when the caller already has them.
pub fn load_theme_registry_with_plugins(
    _cfg: &crate::config::Config,
    plugins: &[crate::plugins::DiscoveredPlugin],
) -> BTreeMap<String, Palette> {
    let mut themes = load_builtin_themes(&crate::paths::schemes_dir());
    for pack in crate::plugins::discover_theme_packs_from_plugins(plugins) {
        let key = pack.name.to_lowercase();
        if key.is_empty() {
            continue;
        }
        let mut p = Palette::from_object(&pack.colors, &pack.name);
        p.extra
            .insert("sourcePlugin".to_string(), Value::String(pack.plugin_id));
        if let Some(wp) = pack.wallpaper {
            p.extra.insert("wallpaper".to_string(), wp);
        }
        if let Some(se) = pack.side_effects {
            p.extra.insert("sideEffects".to_string(), se);
        }
        themes.insert(key, p);
    }
    themes
}

/// The palette the screen should show, mirroring Python `currentPalette`:
/// the system (kdeglobals) palette when following the system, otherwise
/// the active colorscheme, falling back to the system palette when the
/// active name is unknown.
pub fn effective_palette(
    cfg: &crate::config::Config,
    schemes: &BTreeMap<String, Palette>,
    kde: &Palette,
) -> Palette {
    if cfg.is_auto_colorscheme() {
        return kde.clone();
    }
    schemes
        .get(&cfg.active_colorscheme.to_lowercase())
        .cloned()
        .unwrap_or_else(|| kde.clone())
}
