use neoscope_core::config::Config;
use neoscope_core::plugins::{
    DiscoveredPlugin, PluginManifest, PluginRuntimeRegistry, PluginSource,
};
use std::path::PathBuf;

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

fn registry(plugins: &[DiscoveredPlugin]) -> PluginRuntimeRegistry {
    PluginRuntimeRegistry::resolve(plugins, &Config::default())
}

#[test]
fn longest_prefix_routes_window_not_emoji() {
    let plugins = vec![
        plugin("emoji", &[":", "/emo", "/emoji"]),
        plugin("window", &["/w", ":w"]),
        plugin("google", &[]),
    ];
    let reg = registry(&plugins);
    for (query, prefix, idx, remainder) in [
        (":w", ":w", 1usize, ""),
        (":w ", ":w", 1, ""),
        (":w foo", ":w", 1, "foo"),
        ("/w", "/w", 1, ""),
        ("/w foo", "/w", 1, "foo"),
    ] {
        let m = reg
            .match_command(query)
            .unwrap_or_else(|| panic!("no match for {query}"));
        assert_eq!(m.prefix, prefix);
        assert_eq!(m.plugin_indices, vec![idx]);
        assert_eq!(m.remainder, remainder);
    }
}

#[test]
fn colon_shortcode_routes_emoji() {
    let plugins = vec![plugin("emoji", &[":"]), plugin("window", &[":w"])];
    let reg = registry(&plugins);
    let m = reg.match_command(":rocket:").expect("shortcode match");
    assert_eq!(m.prefix, ":");
    assert_eq!(m.plugin_indices, vec![0]);
    assert_eq!(m.remainder, "rocket:");
}

#[test]
fn unknown_prefix_returns_none() {
    let plugins = vec![plugin("emoji", &["/emo"]), plugin("window", &["/w"])];
    let reg = registry(&plugins);
    assert!(reg.match_command("hello").is_none());
    assert!(reg.match_command("/unknown").is_none());
}

#[test]
fn config_override_takes_effect() {
    let plugins = vec![plugin("window", &["/w"])];
    let mut cfg = Config::default();
    cfg.plugins.insert(
        "window".to_string(),
        serde_json::json!({"enabled": true, "commandPrefixes": [":win "]})
            .as_object()
            .unwrap()
            .clone()
            .into(),
    );
    let reg = PluginRuntimeRegistry::resolve(&plugins, &cfg);
    let m = reg.match_command(":win foo").expect("override prefix");
    assert_eq!(m.prefix, ":win");
    assert_eq!(m.remainder, "foo");
    assert!(reg.match_command("/w foo").is_none());
}

#[test]
fn duplicate_prefixes_are_deterministic() {
    let plugins = vec![plugin("a", &["/dup"]), plugin("b", &["/dup"])];
    let reg = registry(&plugins);
    let m = reg.match_command("/dup x").expect("duplicate match");
    assert_eq!(m.plugin_indices, vec![0, 1]);
    assert_eq!(m.remainder, "x");
}

#[test]
fn slash_without_command_is_not_command_mode() {
    let plugins = vec![plugin("cmd", &["/cmd"]), plugin("window", &["/w"])];
    let reg = registry(&plugins);
    assert!(reg.match_command("/").is_none());
}
