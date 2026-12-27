fn main() {
    // P2-T01 manual check: load config.json (base dir from NEO_SCOPE_DIR,
    // else ./src when present) and print the effective settings. Real
    // daemon behaviour lands in later phases.
    let cfg = neoscope_core::config::Config::load();
    println!("{} (Rust rewrite)", neoscope_core::PROGRAM_NAME);
    println!(
        "config: followSystem={} activeColorscheme={} bufferTimeoutMs={} maxResults={} \
         maxVisibleRows={} searchPosition={} plugins={} extraKeys={}",
        cfg.follow_system,
        cfg.active_colorscheme,
        cfg.buffer_timeout_ms,
        cfg.max_results,
        cfg.max_visible_rows
            .map_or_else(|| "none".to_string(), |n| n.to_string()),
        cfg.search_position.as_str(),
        cfg.plugins.len(),
        cfg.extra.len(),
    );
    println!("plugin api {}", neoscope_plugin_sdk::API_VERSION);

    // P2-T02 manual check: builtin colorschemes + effective system palette.
    let schemes = neoscope_core::palette::load_builtin_themes(&neoscope_core::paths::schemes_dir());
    let names: Vec<&str> = schemes.keys().map(String::as_str).collect();
    println!("colorschemes=[{}]", names.join(","));
    let pal = neoscope_core::palette::read_kde_palette(&neoscope_core::paths::kdeglobals_path());
    println!(
        "palette: name={} bg={} surface={} fg={} muted={} accent={} border={}",
        pal.name, pal.bg, pal.surface, pal.fg, pal.muted, pal.accent, pal.border
    );
}
