//! Plugin manifest discovery and validation (protocol v4).
//!
//! Discovers plugin folders from the extras dir (lowest priority), the
//! builtin dir, then the user plugins dir (highest, overrides same id).
//! Validation is lenient but safe: invalid/incompatible/disabled plugins
//! are skipped with warnings and never block other plugins.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::Config;

/// Supported manifest api version for the Rust rewrite.
pub const PLUGIN_API: i64 = 4;

/// Where a plugin was discovered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginSource {
    /// Core plugin baked into Neoscope (`./builtin/`).
    Builtin,
    /// Shipped extra plugin (`./extras/`, legacy/optional).
    Bundled,
    /// User override/install (`~/.config/neoscope/plugins/`).
    User,
}

impl PluginSource {
    /// Stable label for display/manual checks.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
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
    /// Input placeholder shown while one of this plugin's command prefixes
    /// is active (`commandPlaceholder`, empty = core fallback `Search…`).
    pub command_placeholder: String,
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
        &crate::paths::builtin_dir(),
        &crate::paths::user_plugins_dir(),
        cfg,
    )
}

/// Discover plugins from explicit dirs (priority: extras, then builtin,
/// then user plugins — later dirs override earlier ones for the same id).
pub fn discover_plugins_from(
    extras_dir: &Path,
    builtin_dir: &Path,
    user_dir: &Path,
    cfg: &Config,
) -> Vec<DiscoveredPlugin> {
    let mut found: BTreeMap<String, DiscoveredPlugin> = BTreeMap::new();

    for (base, source) in [
        (extras_dir, PluginSource::Bundled),
        (builtin_dir, PluginSource::Builtin),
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

/// Resolve candidates for a global UI slot (e.g. `launchIndicator`),
/// ordered by replacement priority: User > Bundled/extras > Builtin.
///
/// Unlike per-id plugin discovery, different plugin ids compete here so an
/// extras plugin can replace a builtin visual without sharing its id.
pub fn global_ui_slot_candidates<'a>(
    plugins: &'a [DiscoveredPlugin],
    slot: &str,
) -> Vec<(&'a DiscoveredPlugin, String)> {
    let slot = slot.trim();
    if slot.is_empty() {
        return Vec::new();
    }
    fn priority(source: PluginSource) -> u8 {
        match source {
            PluginSource::User => 2,
            PluginSource::Bundled => 1,
            PluginSource::Builtin => 0,
        }
    }
    let mut out: Vec<(&DiscoveredPlugin, String)> = Vec::new();
    for p in plugins {
        let rel = p
            .manifest
            .raw
            .get("uiSlots")
            .and_then(Value::as_object)
            .and_then(|m| m.get(slot))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if rel.is_empty() {
            continue;
        }
        out.push((p, rel.to_string()));
    }
    out.sort_by(|(pa, _), (pb, _)| {
        priority(pb.source)
            .cmp(&priority(pa.source))
            .then_with(|| pa.manifest.id.cmp(&pb.manifest.id))
    });
    out
}

/// Discover data-only theme pack entries from enabled plugin manifests.
pub fn discover_theme_packs(cfg: &Config) -> Vec<ThemePackTheme> {
    discover_theme_packs_from(
        &crate::paths::extras_dir(),
        &crate::paths::builtin_dir(),
        &crate::paths::user_plugins_dir(),
        cfg,
    )
}

/// Discover data-only theme pack entries from explicit plugin dirs.
pub fn discover_theme_packs_from(
    extras_dir: &Path,
    builtin_dir: &Path,
    user_dir: &Path,
    cfg: &Config,
) -> Vec<ThemePackTheme> {
    let plugins = discover_plugins_from(extras_dir, builtin_dir, user_dir, cfg);
    discover_theme_packs_from_plugins(&plugins)
}

/// Extract theme pack entries from already-discovered plugins.
pub fn discover_theme_packs_from_plugins(plugins: &[DiscoveredPlugin]) -> Vec<ThemePackTheme> {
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
                return crate::config::python_truthy(enabled);
            }
        }
    }
    manifest.enabled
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
    let command_placeholder = obj
        .get("commandPlaceholder")
        .and_then(Value::as_str)
        .map(str::trim)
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
        command_placeholder,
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
    use std::collections::HashMap;

    let n = plugins.len();
    let mut base: Vec<usize> = (0..n).collect();
    // Stable group partition: non-slash (0) then slash-command (1).
    base.sort_by_key(|&i| {
        if plugins[i].manifest.command_prefixes.is_empty() {
            0usize
        } else {
            1usize
        }
    });

    let id_to_idx: HashMap<&str, usize> = plugins
        .iter()
        .enumerate()
        .map(|(i, p)| (p.manifest.id.as_str(), i))
        .collect();

    // Edge target -> dependent for each valid `after` constraint.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indegree: Vec<usize> = vec![0; n];
    for &i in &base {
        let Some(after) = plugins[i]
            .manifest
            .after
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(&target) = id_to_idx.get(after) else {
            continue;
        };
        if target == i {
            continue;
        }
        adj[target].push(i);
        indegree[i] += 1;
    }

    // Kahn's algorithm with base order as the deterministic tie-break.
    // A remaining cycle is broken by taking the earliest base-order node,
    // so cyclic `after` constraints never oscillate.
    let mut order = Vec::with_capacity(n);
    let mut used = vec![false; n];
    for _ in 0..n {
        let next = base
            .iter()
            .copied()
            .find(|&i| !used[i] && indegree[i] == 0)
            .or_else(|| base.iter().copied().find(|&i| !used[i]));
        let Some(idx) = next else {
            break;
        };
        used[idx] = true;
        order.push(idx);
        for &dependent in &adj[idx] {
            indegree[dependent] = indegree[dependent].saturating_sub(1);
        }
    }
    order
}

fn same_json_type(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::Null, _)
            | (Value::Bool(_), Value::Bool(_))
            | (Value::Number(_), Value::Number(_))
            | (Value::String(_), Value::String(_))
            | (Value::Array(_), Value::Array(_))
            | (Value::Object(_), Value::Object(_))
    )
}

fn warn_option_once(plugin_id: &str, key: &str, reason: &str) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    type WarnedSet = Mutex<HashSet<(String, String)>>;
    static WARNED: OnceLock<WarnedSet> = OnceLock::new();
    let set = WARNED.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut guard) = set.lock() {
        if guard.insert((plugin_id.to_string(), key.to_string())) {
            eprintln!("warning: plugin '{plugin_id}' option '{key}': {reason}");
        }
    }
}

/// Resolved plugin prefix information for command routing.
#[derive(Debug, Clone, Default)]
pub struct PluginRuntimeRegistry {
    entries: Vec<ResolvedPlugin>,
    prefix_index: BTreeMap<String, Vec<usize>>,
}

/// One plugin with its resolved command prefixes and normal-search order.
#[derive(Debug, Clone)]
pub struct ResolvedPlugin {
    /// Index into the daemon's `plugins` vector.
    pub plugin_index: usize,
    /// Plugin id.
    pub id: String,
    /// Normalized command prefixes (trimmed, lowercase).
    pub prefixes: Vec<String>,
}

/// Resolved command-mode match for a query.
#[derive(Debug, Clone)]
pub struct CommandMatch {
    /// Matched prefix (empty or "/" for legacy slash-all).
    pub prefix: String,
    /// Search text after the prefix.
    pub remainder: String,
    /// Plugin indices to query, in deterministic order.
    pub plugin_indices: Vec<usize>,
}

impl PluginRuntimeRegistry {
    /// Resolve all config/plugin prefixes once for runtime routing.
    pub fn resolve(plugins: &[DiscoveredPlugin], cfg: &Config) -> Self {
        let order = order_for_normal_search(plugins);
        let mut entries = Vec::new();
        let mut prefix_index: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for plugin_index in order {
            let plugin = &plugins[plugin_index];
            let section = cfg.plugins.get(&plugin.manifest.id);
            let raw_prefixes =
                effective_command_prefixes(&plugin.manifest.command_prefixes, section);
            let mut prefixes: Vec<String> = Vec::new();
            for raw in raw_prefixes {
                let normalized = raw.trim().to_lowercase();
                if normalized.is_empty() || prefixes.contains(&normalized) {
                    continue;
                }
                prefixes.push(normalized.clone());
            }
            let entry_idx = entries.len();
            for prefix in &prefixes {
                prefix_index
                    .entry(prefix.clone())
                    .or_default()
                    .push(entry_idx);
            }
            entries.push(ResolvedPlugin {
                plugin_index,
                id: plugin.manifest.id.clone(),
                prefixes,
            });
        }
        for (prefix, owners) in &prefix_index {
            if owners.len() > 1 {
                let ids: Vec<&str> = owners.iter().map(|&i| entries[i].id.as_str()).collect();
                eprintln!(
                    "warning: command prefix '{prefix}' is claimed by multiple plugins: {}",
                    ids.join(", ")
                );
            }
        }
        Self {
            entries,
            prefix_index,
        }
    }

    /// Resolved plugins in effective normal-search order.
    pub fn resolved(&self) -> &[ResolvedPlugin] {
        &self.entries
    }

    /// Normalized prefixes for a plugin index.
    pub fn prefixes_for(&self, plugin_index: usize) -> &[String] {
        self.entries
            .iter()
            .find(|e| e.plugin_index == plugin_index)
            .map(|e| e.prefixes.as_slice())
            .unwrap_or(&[])
    }

    /// Resolve a query against the configured plugin prefixes.
    pub fn match_command(&self, query: &str) -> Option<CommandMatch> {
        let q = query.trim_start();
        if q.is_empty() {
            return None;
        }
        let lower = q.to_lowercase();
        let mut best: Option<(&String, usize, Vec<usize>)> = None;
        for (prefix, owners) in &self.prefix_index {
            if !prefix_matches(&lower, prefix) {
                continue;
            }
            let better = match &best {
                Some((best_prefix, _, _)) => prefix.len() > best_prefix.len(),
                None => true,
            };
            if better {
                let plugin_indices: Vec<usize> = owners
                    .iter()
                    .map(|&entry_idx| self.entries[entry_idx].plugin_index)
                    .collect();
                best = Some((prefix, prefix.len(), plugin_indices));
            }
        }
        let (prefix, len, plugin_indices) = best?;
        let remainder = q.get(len..).unwrap_or("").trim_start().to_string();
        Some(CommandMatch {
            prefix: prefix.clone(),
            remainder,
            plugin_indices,
        })
    }
}

fn prefix_matches(lower_query: &str, prefix: &str) -> bool {
    if prefix.ends_with(':') {
        return lower_query.starts_with(prefix);
    }
    lower_query == prefix
        || (lower_query.starts_with(prefix)
            && lower_query
                .as_bytes()
                .get(prefix.len())
                .is_some_and(u8::is_ascii_whitespace))
}

/// Effective command prefixes for a plugin: manifest `commandPrefixes`,
/// optionally overridden by `config.plugins.<id>.commandPrefixes`.
pub fn effective_command_prefixes(
    manifest_prefixes: &[String],
    user_section: Option<&Value>,
) -> Vec<String> {
    if let Some(arr) = user_section
        .and_then(|s| s.get("commandPrefixes"))
        .and_then(Value::as_array)
    {
        let overridden: Vec<String> = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !overridden.is_empty() {
            return overridden;
        }
    }
    manifest_prefixes.to_vec()
}

/// Build the single effective `options` object for a plugin by shallow-merging
/// `config.plugins.<id>` (`user_section`) over `manifest.options`.
///
/// - User values override manifest defaults for matching keys.
/// - `enabled` is ignored (core-controlled metadata).
/// - Type mismatches against a declared default warn once and fall back to the
///   manifest default.
/// - Unknown keys warn once (non-fatal) and are preserved.
pub fn effective_plugin_options(
    plugin_id: &str,
    manifest_options: Option<&Value>,
    user_section: Option<&Value>,
) -> Value {
    let mut merged = match manifest_options {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    };

    if let Some(Value::Object(user)) = user_section {
        for (key, user_val) in user {
            if key == "enabled" {
                continue;
            }
            if let Some(default_val) = merged.get(key) {
                if !same_json_type(default_val, user_val) {
                    warn_option_once(
                        plugin_id,
                        key,
                        "invalid type in user config, falling back to manifest default",
                    );
                    continue;
                }
            } else {
                warn_option_once(plugin_id, key, "unknown option key in user config");
            }
            merged.insert(key.clone(), user_val.clone());
        }
    }

    Value::Object(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn effective_plugin_options_uses_manifest_defaults() {
        let manifest = json!({"mru": true, "limit": 8});
        let eff = effective_plugin_options("sample-plugin", Some(&manifest), None);
        assert_eq!(eff, json!({"mru": true, "limit": 8}));
    }

    #[test]
    fn effective_plugin_options_overrides_and_ignores_enabled() {
        let manifest = json!({"mru": true, "limit": 8});
        let user = json!({"enabled": true, "mru": false});
        let eff = effective_plugin_options("sample-plugin", Some(&manifest), Some(&user));
        assert_eq!(eff, json!({"mru": false, "limit": 8}));
    }

    #[test]
    fn effective_plugin_options_falls_back_on_type_mismatch() {
        let manifest = json!({"mru": true, "limit": 8});
        let user = json!({"mru": "not-a-bool", "limit": 12});
        let eff = effective_plugin_options("sample-plugin", Some(&manifest), Some(&user));
        assert_eq!(eff, json!({"mru": true, "limit": 12}));
    }

    #[test]
    fn effective_plugin_options_handles_missing_and_unknown_keys() {
        let eff = effective_plugin_options("custom", None, Some(&json!({"foo": "bar"})));
        assert_eq!(eff, json!({"foo": "bar"}));
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "neoscope-discovery-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_plugin(base: &std::path::Path, id: &str, enabled: bool) {
        let dir = base.join(id);
        fs::create_dir_all(&dir).unwrap();
        let manifest = serde_json::json!({
            "id": id,
            "name": id,
            "version": "1.0.0",
            "api": PLUGIN_API,
            "enabled": enabled,
        });
        fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    }

    fn sources(plugins: &[DiscoveredPlugin]) -> BTreeMap<String, PluginSource> {
        plugins
            .iter()
            .map(|p| (p.manifest.id.clone(), p.source))
            .collect()
    }

    #[test]
    fn builtin_overrides_extras_and_user_overrides_builtin() {
        let root = temp_root("order");
        let extras = root.join("extras");
        let builtin = root.join("builtin");
        let user = root.join("user");
        write_plugin(&extras, "dup", true);
        write_plugin(&builtin, "dup", true);
        write_plugin(&extras, "extra-only", true);
        write_plugin(&builtin, "builtin-only", true);

        let cfg = Config::default();
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        let map = sources(&plugins);
        assert_eq!(map.get("dup"), Some(&PluginSource::Builtin));
        assert_eq!(map.get("extra-only"), Some(&PluginSource::Bundled));
        assert_eq!(map.get("builtin-only"), Some(&PluginSource::Builtin));

        write_plugin(&user, "dup", true);
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        let map = sources(&plugins);
        assert_eq!(map.get("dup"), Some(&PluginSource::User));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn disabled_user_override_hides_builtin() {
        let root = temp_root("disabled");
        let extras = root.join("extras");
        let builtin = root.join("builtin");
        let user = root.join("user");
        write_plugin(&builtin, "dup", true);
        write_plugin(&user, "dup", false);

        let cfg = Config::default();
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        assert!(plugins.iter().all(|p| p.manifest.id != "dup"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_dirs_are_skipped() {
        let root = temp_root("missing");
        let cfg = Config::default();
        let plugins = discover_plugins_from(
            &root.join("nope-extras"),
            &root.join("nope-builtin"),
            &root.join("nope-user"),
            &cfg,
        );
        assert!(plugins.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn global_ui_slot_prefers_user_then_extras_then_builtin() {
        let root = temp_root("slot");
        let extras = root.join("extras");
        let builtin = root.join("builtin");
        let user = root.join("user");
        let write_slot = |base: &std::path::Path, id: &str| {
            let dir = base.join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("plugin.json"),
                serde_json::json!({
                    "id": id,
                    "name": id,
                    "version": "1.0.0",
                    "api": PLUGIN_API,
                    "enabled": true,
                    "uiSlots": {"launchIndicator": "loading.qml"},
                })
                .to_string(),
            )
            .unwrap();
            fs::write(dir.join("loading.qml"), "import QtQuick\nItem {}\n").unwrap();
        };
        write_slot(&builtin, "builtin-loader");
        let cfg = Config::default();
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        let cands = global_ui_slot_candidates(&plugins, "launchIndicator");
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].0.manifest.id, "builtin-loader");

        write_slot(&extras, "custom-loader");
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        let cands = global_ui_slot_candidates(&plugins, "launchIndicator");
        assert_eq!(cands[0].0.manifest.id, "custom-loader");
        assert_eq!(cands[0].0.source, PluginSource::Bundled);

        write_slot(&user, "user-loader");
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        let cands = global_ui_slot_candidates(&plugins, "launchIndicator");
        assert_eq!(cands[0].0.manifest.id, "user-loader");
        assert_eq!(cands[0].0.source, PluginSource::User);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn manifest_parses_command_placeholder() {
        let root = temp_root("placeholder");
        let extras = root.join("extras");
        let builtin = root.join("builtin");
        let user = root.join("user");
        let dir = extras.join("yt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.json"),
            serde_json::json!({
                "id": "yt",
                "name": "YouTube",
                "version": "1.0.0",
                "api": PLUGIN_API,
                "enabled": true,
                "commandPrefixes": ["/yt"],
                "commandPlaceholder": "  Search YouTube…  ",
            })
            .to_string(),
        )
        .unwrap();
        let cfg = Config::default();
        let plugins = discover_plugins_from(&extras, &builtin, &user, &cfg);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].manifest.command_placeholder, "Search YouTube…");
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;
    use serde_json::json;

    fn plugin(id: &str, prefixes: &[&str]) -> DiscoveredPlugin {
        DiscoveredPlugin {
            manifest: PluginManifest {
                id: id.to_string(),
                name: id.to_string(),
                version: "1.0.0".to_string(),
                enabled: true,
                description: String::new(),
                icon: String::new(),
                search_bar_icon: String::new(),
                show_when: "always".to_string(),
                exec: None,
                command_prefixes: prefixes.iter().map(|p| p.to_string()).collect(),
                command_placeholder: String::new(),
                after: None,
                raw: serde_json::Map::new(),
            },
            dir: PathBuf::from("/tmp").join(id),
            source: PluginSource::Bundled,
        }
    }

    #[test]
    fn longest_prefix_wins_for_colon() {
        let plugins = vec![
            plugin("alpha", &[":", "/emo"]),
            plugin("beta", &["/w", ":w"]),
            plugin("gamma", &[]),
        ];
        let reg = PluginRuntimeRegistry::resolve(&plugins, &Config::default());
        let cm = reg.match_command(":w ").expect("window prefix");
        assert_eq!(cm.prefix, ":w");
        assert_eq!(cm.plugin_indices, vec![1]);
        assert_eq!(cm.remainder, "");
        let cm = reg.match_command(":rocket:").expect("emoji colon");
        assert_eq!(cm.prefix, ":");
        assert_eq!(cm.plugin_indices, vec![0]);
        assert_eq!(cm.remainder, "rocket:");
        assert!(reg.match_command("hello").is_none());
    }

    #[test]
    fn config_overrides_prefixes() {
        let plugins = vec![plugin("beta", &["/w"])];
        let mut cfg = Config::default();
        cfg.plugins.insert(
            "beta".to_string(),
            json!({"enabled": true, "commandPrefixes": [":win "]})
                .as_object()
                .unwrap()
                .clone()
                .into(),
        );
        let reg = PluginRuntimeRegistry::resolve(&plugins, &cfg);
        let cm = reg.match_command(":win foo").expect("override prefix");
        assert_eq!(cm.prefix, ":win");
        assert_eq!(cm.remainder, "foo");
        assert!(reg.match_command("/w foo").is_none());
    }
}
