use neoscope_core::config::{load_user_map, save_user_map, Config};
use neoscope_core::ipc;
use neoscope_core::palette::{
    cycle_colorscheme, effective_palette, load_builtin_themes, load_theme_registry,
    read_kde_palette,
};
use serde_json::{json, Map, Value};
use std::io::IsTerminal;

fn color_enabled_stdout() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn color_enabled_stderr() -> bool {
    std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn style(text: &str, code: &str, enabled: bool) -> String {
    if enabled {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn dim(text: &str, enabled: bool) -> String {
    style(text, "2", enabled)
}

fn warn_label(enabled: bool) -> String {
    style("WARN", "1;33", enabled)
}

fn info_label(enabled: bool) -> String {
    style("INFO", "1;36", enabled)
}

fn error_label(enabled: bool) -> String {
    style("error", "1;31", enabled)
}

fn print_warn(msg: &str) {
    let enabled = color_enabled_stderr();
    eprintln!("{}: {msg}", warn_label(enabled));
}

fn print_info(msg: &str) {
    let enabled = color_enabled_stderr();
    eprintln!("{}: {msg}", info_label(enabled));
}

fn main() {
    if let Err(err) = run() {
        let enabled = color_enabled_stderr();
        eprintln!("{}: {err}", error_label(enabled));
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let json_out = take_flag(&mut args, "--json");
    let help = take_flag(&mut args, "--help") || take_flag(&mut args, "-h");
    let yes = take_flag(&mut args, "--yes");

    if help {
        print_help();
        return Ok(());
    }

    match args.as_slice() {
        // Daemon / IPC
        [cmd] if cmd == "daemon" => {
            ipc::serve(&neoscope_core::paths::socket_path())?;
        }
        [cmd] if cmd == "ping" => {
            let resp = send(&json!({"cmd":"ping"}))?;
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "hide" => {
            let resp = send(&json!({"cmd":"hide"}))?;
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "open" || cmd == "toggle" => {
            let resp = send(&json!({"cmd": cmd}))?;
            print_response(&resp, json_out);
        }
        [cmd, seed] if cmd == "open" || cmd == "toggle" => {
            let resp = send(&json!({"cmd": cmd, "seed": seed}))?;
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "flush" => {
            let resp = send(&json!({"cmd":"flush"}))?;
            print_response(&resp, json_out);
        }
        [cmd, key] if cmd == "buffer-key" => {
            let resp = send(&json!({"cmd":"buffer_key","key": key}))?;
            print_response(&resp, json_out);
        }
        [cmd, query] if cmd == "search" => {
            let resp = send(&json!({"cmd":"search","query": query}))?;
            print_response(&resp, json_out);
        }
        [cmd, exec] if cmd == "launch-exec" => {
            let resp = send(&json!({"cmd":"launch","exec": exec}))?;
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "reload" => {
            let resp = send(&json!({"cmd":"reload_config"}))?;
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "clear-cache" => {
            print_warn(
                "clear-cache will wipe plugin caches (including clipboard history) and rebuild the app index.",
            );
            let confirmed = if yes {
                true
            } else {
                eprint!("Proceed? [y/N]: ");
                use std::io::Write as _;
                let _ = std::io::stderr().flush();
                let mut line = String::new();
                std::io::stdin()
                    .read_line(&mut line)
                    .map_err(|e| format!("failed to read confirmation: {e}"))?;
                let answer = line.trim();
                answer == "y" || answer == "Y" || answer == "yes" || answer == "YES"
            };
            if !confirmed {
                print_info("clear-cache cancelled.");
                let resp = json!({"ok": false, "cancelled": true});
                print_response(&resp, json_out);
                return Ok(());
            }
            let resp = match send(&json!({"cmd":"clear_cache"})) {
                Ok(resp) => resp,
                Err(_) => json!({"ok": true, "cleared": [], "stopped": true}),
            };
            print_response(&resp, json_out);
        }
        [cmd] if cmd == "commands" => {
            let resp = send(&json!({"cmd":"commands"}))?;
            print_response(&resp, json_out);
        }
        [cmd, name] if cmd == "command" => {
            let resp = send(&json!({"cmd":"command","name": name}))?;
            print_response(&resp, json_out);
        }
        [cmd, name, token] if cmd == "command" => {
            let resp = send(&json!({"cmd":"command","name": name, "confirm_token": token}))?;
            print_response(&resp, json_out);
        }
        [cmd, name] if cmd == "arm-command" => {
            let resp = send(&json!({"cmd":"arm_command","name": name}))?;
            print_response(&resp, json_out);
        }

        // Colorschemes / plugins
        [cmd] if cmd == "list-colorschemes" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let names: Vec<String> = schemes.keys().cloned().collect();
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": true, "colorschemes": names}))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("colorschemes={}", names.len());
                for name in &names {
                    println!("{name}");
                }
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
                    names.join(", ")
                ));
            }
            save_user_change(|map| {
                map.insert("followSystem".to_string(), Value::Bool(false));
                map.insert("activeColorscheme".to_string(), Value::String(key.clone()));
            })?;
            let cfg = Config::load();
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
        }
        [cmd, value] if cmd == "follow-system" => {
            let enabled = match value.to_lowercase().as_str() {
                "on" | "true" | "1" | "yes" => true,
                "off" | "false" | "0" | "no" => false,
                _ => {
                    return Err(format!(
                        "invalid follow-system value '{value}' (use: on|off)"
                    ))
                }
            };
            save_user_change(|map| {
                map.insert("followSystem".to_string(), Value::Bool(enabled));
            })?;
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
        }
        [cmd] if cmd == "plugins" || cmd == "--list-plugins" => {
            let cfg = Config::load();
            let plugins = neoscope_core::plugins::discover_plugins(&cfg);
            let theme_packs = neoscope_core::plugins::discover_theme_packs(&cfg);
            if json_out {
                let items: Vec<Value> = plugins
                    .iter()
                    .map(|p| {
                        json!({
                            "id": p.manifest.id,
                            "name": p.manifest.name,
                            "version": p.manifest.version,
                            "api": neoscope_core::plugins::PLUGIN_API,
                            "source": p.source.as_str(),
                            "manifest_enabled": p.manifest.enabled,
                            "exec": p.manifest.exec,
                            "dir": p.dir.display().to_string(),
                        })
                    })
                    .collect();
                let themes: Vec<Value> = theme_packs
                    .iter()
                    .map(|t| json!({"name": t.name, "plugin": t.plugin_id}))
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(
                        &json!({"ok": true, "plugins": items, "theme_packs": themes})
                    )
                    .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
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
        }

        // Manual/debug commands
        [cmd] if cmd == "--list-apps" => {
            let apps = neoscope_core::apps::load_desktop_apps();
            if json_out {
                let items: Vec<Value> = apps
                    .iter()
                    .map(|app| {
                        json!({
                            "id": app.id,
                            "name": app.name,
                            "exec": app.exec,
                            "icon": app.icon,
                            "terminal": app.terminal,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": true, "apps": items, "count": apps.len()}))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("apps={}", apps.len());
                for app in &apps {
                    println!(
                        "app: {} name={:?} exec={:?} icon={} terminal={}",
                        app.id, app.name, app.exec, app.icon, app.terminal
                    );
                }
            }
        }
        [cmd, query] if cmd == "--search-apps" => {
            print_app_search(query, 10, json_out)?;
        }
        [cmd, query, limit] if cmd == "--search-apps" => {
            let limit: usize = limit
                .parse()
                .map_err(|_| format!("invalid limit '{limit}' (expected integer)"))?;
            print_app_search(query, limit, json_out)?;
        }
        [cmd, file] if cmd == "--launch-argv" => {
            let path = std::path::PathBuf::from(file);
            let entry = neoscope_core::apps::load_entry_from_file(&path)
                .ok_or_else(|| format!("cannot load launchable desktop entry: {file}"))?;
            let argv = neoscope_core::apps::launch_argv(&entry)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(
                        &json!({"ok": true, "terminal": entry.terminal, "argv": argv})
                    )
                    .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("terminal={}", entry.terminal);
                println!("argv={argv:?}");
            }
        }
        [cmd, file] if cmd == "--launch" => {
            let path = std::path::PathBuf::from(file);
            let entry = neoscope_core::apps::load_entry_from_file(&path)
                .ok_or_else(|| format!("cannot load launchable desktop entry: {file}"))?;
            let argv = neoscope_core::apps::launch_argv(&entry)?;
            let child = neoscope_core::apps::launch_entry(&entry)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": true, "terminal": entry.terminal, "argv": argv, "pid": child.id()}))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("terminal={}", entry.terminal);
                println!("argv={argv:?}");
                println!("pid={}", child.id());
            }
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
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": true, "init": init, "result": result}))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("init={init}");
                println!("result={result}");
            }
        }

        // Summary / cycle
        [] => {
            let cfg = Config::load();
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
        }
        [cmd] if cmd == "--cycle-colorscheme" || cmd == "cycle-colorscheme" => {
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            let names: Vec<String> = schemes.keys().cloned().collect();
            cycle_and_print(&names, &schemes, 1, json_out)?;
        }
        [cmd, delta] if cmd == "--cycle-colorscheme" || cmd == "cycle-colorscheme" => {
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            let names: Vec<String> = schemes.keys().cloned().collect();
            let delta: i64 = delta
                .parse()
                .map_err(|_| format!("invalid cycle delta '{delta}' (expected integer)"))?;
            cycle_and_print(&names, &schemes, delta, json_out)?;
        }

        [cmd] if cmd == "help" => {
            print_help();
        }
        _ => {
            return Err(usage_error(&args));
        }
    }
    Ok(())
}

fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() != before
}

fn send(req: &Value) -> Result<Value, String> {
    ipc::send_request(&neoscope_core::paths::socket_path(), req)
}

fn print_response(resp: &Value, _json_out: bool) {
    // IPC responses are JSON already; --json keeps machine output stable.
    println!(
        "{}",
        serde_json::to_string(resp).unwrap_or_else(|_| "{}".to_string())
    );
}

fn usage_error(args: &[String]) -> String {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let hint = dim("Run `neoscope --help` for usage.", color_enabled_stderr());
    if cmd.is_empty() {
        format!("missing command. {hint}")
    } else {
        format!("unknown command '{cmd}'. {hint}")
    }
}

fn print_help() {
    println!(
        "{} - keyboard-driven launcher/command palette",
        neoscope_core::PROGRAM_NAME
    );
    println!();
    println!("Usage:");
    println!("  neoscope [--json] <command> [args]");
    println!("  neoscope --help");
    println!();
    println!("Commands:");
    println!("  daemon                         Run the daemon (foreground)");
    println!("  ping                           Check daemon status");
    println!("  open [text]                    Open launcher (optional seed text)");
    println!("  toggle [text]                  Toggle launcher (optional seed text)");
    println!("  hide                           Hide launcher");
    println!("  flush                          Flush pending input buffer");
    println!("  buffer-key <key>               Send one buffered key");
    println!("  search <query>                 Search via daemon");
    println!("  launch-exec <exec>             Launch desktop exec string");
    println!("  reload                         Reload daemon config/plugins");
    println!("  clear-cache [--yes]            Clear plugin caches (prompts unless --yes)");
    println!("  commands                       List available /commands");
    println!("  command <name> [token]         Run /command (token for confirmation)");
    println!("  arm-command <name>             Arm dangerous /command");
    println!("  list-colorschemes              List available colorschemes");
    println!("  set-colorscheme <name>         Set active colorscheme");
    println!("  follow-system on|off           Enable/disable system colorscheme follow");
    println!("  cycle-colorscheme [delta]      Cycle colorscheme");
    println!("  plugins                        List discovered plugins and theme packs");
    println!();
    println!("Debug / manual:");
    println!("  --list-apps                    List launchable desktop apps");
    println!("  --search-apps <query> [limit]  Search desktop apps");
    println!("  --launch-argv <file.desktop>   Show launch argv for desktop entry");
    println!("  --launch <file.desktop>        Launch desktop entry");
    println!("  --plugin-search <id> <query>   Run a plugin search manually");
    println!();
    println!("Options:");
    println!("  --json                         Emit machine-readable JSON output");
    println!("  --yes                          Auto-confirm prompts (e.g. clear-cache)");
    println!("  -h, --help                     Show this help");
}

fn print_app_search(query: &str, limit: usize, json_out: bool) -> Result<(), String> {
    let apps = neoscope_core::apps::load_desktop_apps();
    let results = neoscope_core::apps::search_apps(&apps, query, limit);
    if json_out {
        let items: Vec<Value> = results
            .iter()
            .map(|app| json!({"id": app.id, "name": app.name, "exec": app.exec}))
            .collect();
        println!(
            "{}",
            serde_json::to_string(&json!({"ok": true, "query": query, "limit": limit, "matches": items, "count": results.len()}))
                .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("matches={}", results.len());
        for app in &results {
            println!("match: {} name={:?} exec={:?}", app.id, app.name, app.exec);
        }
    }
    Ok(())
}

fn cycle_and_print(
    names: &[String],
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
    delta: i64,
    json_out: bool,
) -> Result<(), String> {
    let cfg = Config::load();
    let next = cycle_colorscheme(names, &cfg.active_colorscheme, delta)
        .ok_or_else(|| "no colorschemes available to cycle".to_string())?;
    save_user_change(|map| {
        map.insert("followSystem".to_string(), Value::Bool(false));
        map.insert("activeColorscheme".to_string(), Value::String(next));
    })?;
    let cfg = Config::load();
    if json_out {
        print_summary_json(&cfg, schemes);
    } else {
        print_summary(&cfg, schemes);
    }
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

fn summary_json(
    cfg: &Config,
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
) -> Value {
    let kde = read_kde_palette(&neoscope_core::paths::kdeglobals_path());
    let pal = effective_palette(cfg, schemes, &kde);
    let names: Vec<String> = schemes.keys().cloned().collect();
    let apps = neoscope_core::apps::load_desktop_apps();
    json!({
        "ok": true,
        "name": neoscope_core::PROGRAM_NAME,
        "config": {
            "followSystem": cfg.follow_system,
            "activeColorscheme": cfg.active_colorscheme,
            "bufferTimeoutMs": cfg.buffer_timeout_ms,
            "searchDebounceMs": cfg.search_debounce_ms,
            "maxResults": cfg.max_results,
            "maxVisibleRows": cfg.max_visible_rows,
            "searchPosition": cfg.search_position.as_str(),
            "plugins": cfg.plugins.len(),
            "extraKeys": cfg.extra.len(),
        },
        "pluginApi": neoscope_plugin_sdk::API_VERSION,
        "colorschemes": names,
        "palette": {
            "name": pal.name,
            "bg": pal.bg,
            "surface": pal.surface,
            "fg": pal.fg,
            "muted": pal.muted,
            "accent": pal.accent,
            "border": pal.border,
        },
        "apps": apps.len(),
    })
}

fn print_summary_json(
    cfg: &Config,
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
) {
    println!(
        "{}",
        serde_json::to_string(&summary_json(cfg, schemes)).unwrap_or_else(|_| "{}".to_string())
    );
}

fn print_summary(
    cfg: &Config,
    schemes: &std::collections::BTreeMap<String, neoscope_core::palette::Palette>,
) {
    let s = summary_json(cfg, schemes);
    let color = color_enabled_stdout();
    println!("{} (Rust rewrite)", neoscope_core::PROGRAM_NAME);
    println!(
        "config: followSystem={} activeColorscheme={} bufferTimeoutMs={} searchDebounceMs={} maxResults={} maxVisibleRows={} searchPosition={} plugins={} extraKeys={}",
        cfg.follow_system,
        cfg.active_colorscheme,
        cfg.buffer_timeout_ms,
        cfg.search_debounce_ms,
        cfg.max_results,
        cfg.max_visible_rows
            .map_or_else(|| "none".to_string(), |n| n.to_string()),
        cfg.search_position.as_str(),
        cfg.plugins.len(),
        cfg.extra.len(),
    );
    println!(
        "{}",
        dim(
            &format!("plugin api {}", neoscope_plugin_sdk::API_VERSION),
            color
        )
    );
    let names = s["colorschemes"].as_array().cloned().unwrap_or_default();
    let names: Vec<String> = names
        .into_iter()
        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
        .collect();
    println!(
        "{}",
        dim(&format!("colorschemes=[{}]", names.join(",")), color)
    );
    let p = &s["palette"];
    println!(
        "{}",
        dim(
            &format!(
                "palette: name={} bg={} surface={} fg={} muted={} accent={} border={}",
                p["name"].as_str().unwrap_or(""),
                p["bg"].as_str().unwrap_or(""),
                p["surface"].as_str().unwrap_or(""),
                p["fg"].as_str().unwrap_or(""),
                p["muted"].as_str().unwrap_or(""),
                p["accent"].as_str().unwrap_or(""),
                p["border"].as_str().unwrap_or(""),
            ),
            color
        )
    );
    println!(
        "{}",
        dim(&format!("apps={}", s["apps"].as_u64().unwrap_or(0)), color)
    );
}
