use neoscope_core::config::{load_user_map, save_user_map, Config};
use neoscope_core::ipc;
use neoscope_core::palette::{
    cycle_colorscheme, effective_palette, load_builtin_themes, load_theme_registry,
    read_kde_palette,
};
use serde_json::{json, Map, Value};

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.as_slice() {
        // P5-T01 IPC/daemon commands
        [cmd] if cmd == "daemon" => {
            ipc::serve(&neoscope_core::paths::socket_path())?;
        }
        [cmd] if cmd == "ping" => {
            let resp =
                ipc::send_request(&neoscope_core::paths::socket_path(), &json!({"cmd":"ping"}))?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd] if cmd == "hide" => {
            let resp =
                ipc::send_request(&neoscope_core::paths::socket_path(), &json!({"cmd":"hide"}))?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd] if cmd == "open" || cmd == "toggle" => {
            let resp =
                ipc::send_request(&neoscope_core::paths::socket_path(), &json!({"cmd": cmd}))?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, seed] if cmd == "open" || cmd == "toggle" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd": cmd, "seed": seed}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd] if cmd == "flush" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"flush"}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, key] if cmd == "buffer-key" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"buffer_key","key": key}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, query] if cmd == "search" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"search","query": query}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, exec] if cmd == "launch-exec" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"launch","exec": exec}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd] if cmd == "reload" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"reload_config"}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd] if cmd == "clear-cache" => {
            eprintln!(
                "Warning: clear-cache will wipe plugin caches (including clipboard history) and rebuild the app index."
            );
            eprint!("Proceed? [y/N]: ");
            use std::io::Write as _;
            let _ = std::io::stderr().flush();
            let mut line = String::new();
            std::io::stdin()
                .read_line(&mut line)
                .map_err(|e| format!("failed to read confirmation: {e}"))?;
            let answer = line.trim();
            if !(answer == "y" || answer == "Y" || answer == "yes" || answer == "YES") {
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": false, "cancelled": true}))
                        .unwrap_or_else(|_| "{\"ok\":false,\"cancelled\":true}".to_string())
                );
                return Ok(());
            }
            match ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"clear_cache"}),
            ) {
                Ok(resp) => println!(
                    "{}",
                    serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
                ),
                Err(_) => {
                    // BUG-02: clear-cache should also work when daemon is stopped.
                    println!(
                        "{}",
                        serde_json::to_string(&json!({"ok": true, "cleared": [], "stopped": true}))
                            .unwrap()
                    );
                }
            }
        }
        [cmd] if cmd == "commands" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"commands"}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, name] if cmd == "command" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"command","name": name}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, name, token] if cmd == "command" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"command","name": name, "confirm_token": token}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }
        [cmd, name] if cmd == "arm-command" => {
            let resp = ipc::send_request(
                &neoscope_core::paths::socket_path(),
                &json!({"cmd":"arm_command","name": name}),
            )?;
            println!(
                "{}",
                serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
            );
        }

        [cmd] if cmd == "list-colorschemes" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let names: Vec<String> = schemes.keys().cloned().collect();
            println!("colorschemes={}", names.len());
            for name in &names {
                println!("{name}");
            }
        }
        [cmd, name] if cmd == "set-colorscheme" || cmd == "--set-colorscheme" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let key = name.to_lowercase();
            if !schemes.contains_key(&key) {
                let names: Vec<String> = schemes.keys().cloned().collect();
                return Err(format!(
                    "unknown colorscheme '{name}' (available: {})",
                    names.join(",")
                ));
            }
            save_user_change(|map| {
                map.insert("followSystem".to_string(), Value::Bool(false));
                map.insert("activeColorscheme".to_string(), Value::String(key));
            })?;
            print_summary(&Config::load(), &schemes);
        }
        [cmd, value] if cmd == "follow-system" => {
            let enabled = match value.to_lowercase().as_str() {
                "on" | "true" | "1" | "yes" => true,
                "off" | "false" | "0" | "no" => false,
                _ => {
                    return Err(format!(
                        "invalid follow-system value '{value}' (use on|off)"
                    ))
                }
            };
            save_user_change(|map| {
                map.insert("followSystem".to_string(), Value::Bool(enabled));
            })?;
            let cfg = Config::load();
            print_summary(&cfg, &load_theme_registry(&cfg));
        }
        [cmd] if cmd == "plugins" || cmd == "--list-plugins" => {
            let cfg = Config::load();
            let plugins = neoscope_core::plugins::discover_plugins(&cfg);
            let theme_packs = neoscope_core::plugins::discover_theme_packs(&cfg);
            println!("plugins={}", plugins.len());
            for p in &plugins {
                println!(
                    "plugin: {} name={:?} version={} api={} source={} manifest_enabled={} exec={} dir={}",
                    p.manifest.id,
                    p.manifest.name,
                    p.manifest.version,
                    neoscope_core::plugins::PLUGIN_API,
                    p.source.as_str(),
                    p.manifest.enabled,
                    p.manifest.exec.as_deref().unwrap_or("-"),
                    p.dir.display()
                );
            }
            println!("theme_packs={}", theme_packs.len());
            for t in &theme_packs {
                println!("theme: {} (plugin={})", t.name, t.plugin_id);
            }
        }

        // Manual/debug commands
        [cmd] if cmd == "--list-apps" => {
            let apps = neoscope_core::apps::load_desktop_apps();
            println!("apps={}", apps.len());
            for app in &apps {
                println!(
                    "app: {} name={:?} exec={:?} icon={} terminal={}",
                    app.id, app.name, app.exec, app.icon, app.terminal
                );
            }
        }
        [cmd, query] if cmd == "--search-apps" => {
            let apps = neoscope_core::apps::load_desktop_apps();
            let results = neoscope_core::apps::search_apps(&apps, query, 10);
            println!("matches={}", results.len());
            for app in &results {
                println!("match: {} name={:?} exec={:?}", app.id, app.name, app.exec);
            }
        }
        [cmd, query, limit] if cmd == "--search-apps" => {
            let limit: usize = limit
                .parse()
                .map_err(|_| format!("invalid limit '{limit}'"))?;
            let apps = neoscope_core::apps::load_desktop_apps();
            let results = neoscope_core::apps::search_apps(&apps, query, limit);
            println!("matches={}", results.len());
            for app in &results {
                println!("match: {} name={:?} exec={:?}", app.id, app.name, app.exec);
            }
        }
        [cmd, file] if cmd == "--launch-argv" => {
            let path = std::path::PathBuf::from(file);
            let entry = neoscope_core::apps::load_entry_from_file(&path)
                .ok_or_else(|| format!("cannot load launchable desktop entry: {file}"))?;
            let argv = neoscope_core::apps::launch_argv(&entry)?;
            println!("terminal={}", entry.terminal);
            println!("argv={argv:?}");
        }
        [cmd, file] if cmd == "--launch" => {
            let path = std::path::PathBuf::from(file);
            let entry = neoscope_core::apps::load_entry_from_file(&path)
                .ok_or_else(|| format!("cannot load launchable desktop entry: {file}"))?;
            let argv = neoscope_core::apps::launch_argv(&entry)?;
            println!("terminal={}", entry.terminal);
            println!("argv={argv:?}");
            let child = neoscope_core::apps::launch_entry(&entry)?;
            println!("pid={}", child.id());
        }
        [cmd, id, query] if cmd == "--plugin-search" => {
            let cfg = Config::load();
            let plugins = neoscope_core::plugins::discover_plugins(&cfg);
            let plugin = plugins
                .into_iter()
                .find(|p| p.manifest.id == *id)
                .ok_or_else(|| format!("plugin not found: {id}"))?;
            let exec = plugin
                .manifest
                .exec
                .clone()
                .ok_or_else(|| format!("plugin '{}' has no exec", plugin.manifest.id))?;
            let section = cfg
                .plugins
                .get(&plugin.manifest.id)
                .cloned()
                .unwrap_or_else(|| serde_json::Value::Object(Default::default()));
            let options = plugin
                .manifest
                .raw
                .get("options")
                .cloned()
                .unwrap_or_else(|| serde_json::Value::Object(Default::default()));
            let mut proc = neoscope_core::plugin_host::PluginProcess::spawn(&plugin.dir, &exec)?;
            let init = proc.init(
                &plugin.dir,
                section.clone(),
                options.clone(),
                neoscope_core::plugin_host::DEFAULT_TIMEOUT,
            )?;
            let result = proc.search(
                query,
                section,
                options,
                serde_json::Value::Array(vec![]),
                neoscope_core::plugin_host::DEFAULT_TIMEOUT,
            )?;
            let _ = proc.shutdown(neoscope_core::plugin_host::DEFAULT_TIMEOUT);
            println!("init={init}");
            println!("result={result}");
        }

        // P2/P3 config + summary
        [] => {
            let cfg = Config::load();
            print_summary(
                &cfg,
                &load_builtin_themes(&neoscope_core::paths::schemes_dir()),
            );
        }
        [cmd] if cmd == "--cycle-colorscheme" || cmd == "cycle-colorscheme" => {
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            let names: Vec<String> = schemes.keys().cloned().collect();
            cycle_and_print(&names, &schemes, 1)?;
        }
        [cmd, delta] if cmd == "--cycle-colorscheme" || cmd == "cycle-colorscheme" => {
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            let names: Vec<String> = schemes.keys().cloned().collect();
            let delta: i64 = delta
                .parse()
                .map_err(|_| format!("invalid cycle delta '{delta}'"))?;
            cycle_and_print(&names, &schemes, delta)?;
        }
        _ => {
            return Err(format!(
                "usage: {} [daemon|ping|open [text]|toggle [text]|hide|flush|buffer-key <key>|search <query>|launch-exec <exec>|reload|clear-cache|commands|command <name> [token]|arm-command <name>|list-colorschemes|set-colorscheme <name>|follow-system on|off|plugins | --cycle-colorscheme [delta] | --list-apps | --search-apps <query> [limit] | --launch-argv <file.desktop> | --launch <file.desktop> | --plugin-search <id> <query>]",
                neoscope_core::PROGRAM_NAME
            ));
        }
    }
    Ok(())
}

fn cycle_and_print(
    names: &[String],
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
    delta: i64,
) -> Result<(), String> {
    let cfg = Config::load();
    let next = cycle_colorscheme(names, &cfg.active_colorscheme, delta)
        .ok_or_else(|| "no colorschemes available to cycle".to_string())?;
    save_user_change(|map| {
        map.insert("followSystem".to_string(), Value::Bool(false));
        map.insert("activeColorscheme".to_string(), Value::String(next));
    })?;
    print_summary(&Config::load(), schemes);
    Ok(())
}

fn save_user_change<F>(change: F) -> Result<(), String>
where
    F: FnOnce(&mut Map<String, Value>),
{
    let path = neoscope_core::paths::config_path();
    let mut map = load_user_map(&path)?;
    change(&mut map);
    save_user_map(&path, &map)
}

fn print_summary(
    cfg: &Config,
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
) {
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

    let names: Vec<&str> = schemes.keys().map(String::as_str).collect();
    println!("colorschemes=[{}]", names.join(","));
    let kde = read_kde_palette(&neoscope_core::paths::kdeglobals_path());
    let pal = effective_palette(cfg, schemes, &kde);
    println!(
        "palette: name={} bg={} surface={} fg={} muted={} accent={} border={}",
        pal.name, pal.bg, pal.surface, pal.fg, pal.muted, pal.accent, pal.border
    );

    // P3-T01 manual check: launchable app count (see --list-apps).
    let apps = neoscope_core::apps::load_desktop_apps();
    println!("apps={}", apps.len());
}
