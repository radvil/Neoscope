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

fn main() -> std::process::ExitCode {
    if let Err(err) = run() {
        let enabled = color_enabled_stderr();
        eprintln!("{}: {err}", error_label(enabled));
        return std::process::ExitCode::from(1);
    }
    std::process::ExitCode::SUCCESS
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let json_out = take_flag(&mut args, "--json");
    let help = take_flag(&mut args, "--help") || take_flag(&mut args, "-h");
    let version = take_flag(&mut args, "--version") || take_flag(&mut args, "-V");
    let yes = take_flag(&mut args, "--yes");
    let remove_config = take_flag(&mut args, "--remove-config");
    let remove_plugins = take_flag(&mut args, "--remove-plugins");
    let remove_cache = take_flag(&mut args, "--remove-cache");
    let upgrade_force = take_flag(&mut args, "--force");
    let upgrade_check = take_flag(&mut args, "--check");
    let upgrade_restart = take_flag(&mut args, "--restart");

    if help && args.is_empty() {
        print_help();
        return Ok(());
    }
    if version {
        print_version(json_out);
        return Ok(());
    }

    match args.as_slice() {
        // Group help
        [grp] if help && grp == "daemon" => {
            print_daemon_help();
        }
        [grp] if help && grp == "gui" => {
            print_gui_help();
        }
        [grp] if help && grp == "plugin" => {
            print_plugin_help();
        }
        _ if help => {
            print_help();
        }

        // Daemon commands (`neoscope daemon <subcommand>`)
        [grp, sub] if grp == "daemon" && sub == "start" => {
            ipc::serve(&neoscope_core::paths::socket_path())?;
        }
        [grp, sub] if grp == "daemon" && sub == "status" => {
            let resp = send(&json!({"cmd":"ping"}))?;
            print_response(&resp, json_out);
        }
        [grp, sub] if grp == "daemon" && sub == "reload" => {
            let resp = send(&json!({"cmd":"reload_config"}))?;
            print_response(&resp, json_out);
        }
        [grp, sub] if grp == "daemon" && sub == "clear-cache" => {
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
        [grp, sub, query] if grp == "daemon" && sub == "search" => {
            let resp = send(&json!({"cmd":"search","query": query}))?;
            print_response(&resp, json_out);
        }
        [grp, sub, exec] if grp == "daemon" && sub == "launch-exec" => {
            let resp = send(&json!({"cmd":"launch","exec": exec}))?;
            print_response(&resp, json_out);
        }
        [grp, sub, plugin, id] if grp == "daemon" && sub == "run" => {
            let resp = send(&json!({
                "cmd": "activate",
                "plugin": plugin,
                "payload": {"id": id},
            }))?;
            if resp.get("ok").and_then(Value::as_bool) == Some(true) {
                if let Some(confirm) = resp.get("result").and_then(|r| r.get("confirm")) {
                    let message = confirm
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Confirm action?");
                    let confirm_payload = confirm
                        .get("payload")
                        .cloned()
                        .unwrap_or_else(|| json!({"id": id}));
                    let confirmed = if yes {
                        true
                    } else {
                        eprint!("{message} [y/N]: ");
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
                        print_info("run cancelled.");
                        print_response(&json!({"ok": false, "cancelled": true}), json_out);
                        return Ok(());
                    }
                    let resp2 = send(&json!({
                        "cmd": "activate",
                        "plugin": plugin,
                        "payload": confirm_payload,
                    }))?;
                    print_response(&resp2, json_out);
                    ensure_ok_response(&resp2)?;
                    return Ok(());
                }
            }
            print_response(&resp, json_out);
            ensure_ok_response(&resp)?;
        }
        [grp, sub, ..] if grp == "daemon" && sub == "run" => {
            return Err("Usage: neoscope daemon run <plugin> <id>".to_string());
        }
        [grp, sub] if grp == "daemon" && sub == "run" => {
            return Err("Usage: neoscope daemon run <plugin> <id>".to_string());
        }
        [grp] if grp == "daemon" => {
            print_daemon_help();
        }
        [grp, sub] if grp == "daemon" && sub == "help" => {
            print_daemon_help();
        }
        [grp, sub, ..] if grp == "daemon" => {
            return Err(format!(
                "unknown daemon subcommand '{sub}'. Run `neoscope daemon --help` for usage."
            ));
        }

        // GUI commands (`neoscope gui <subcommand>`)
        [grp, sub] if grp == "gui" && (sub == "open" || sub == "toggle") => {
            let resp = send(&json!({"cmd": sub}))?;
            print_response(&resp, json_out);
        }
        [grp, sub, seed] if grp == "gui" && (sub == "open" || sub == "toggle") => {
            let resp = send(&json!({"cmd": sub, "seed": seed}))?;
            print_response(&resp, json_out);
        }
        [grp, sub] if grp == "gui" && sub == "hide" => {
            let resp = send(&json!({"cmd":"hide"}))?;
            print_response(&resp, json_out);
        }
        [grp, sub] if grp == "gui" && sub == "flush" => {
            let resp = send(&json!({"cmd":"flush"}))?;
            print_response(&resp, json_out);
        }
        [grp, sub, key] if grp == "gui" && sub == "buffer-key" => {
            let resp = send(&json!({"cmd":"buffer_key","key": key}))?;
            print_response(&resp, json_out);
        }
        [grp, sub] if grp == "gui" && sub == "list-colorschemes" => {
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
        [grp, sub, name] if grp == "gui" && sub == "set-colorscheme" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let trimmed = name.trim();
            let value = if trimmed.eq_ignore_ascii_case("auto") {
                "auto".to_string()
            } else {
                let key = trimmed.to_lowercase();
                if !schemes.contains_key(&key) {
                    let names: Vec<String> = schemes.keys().cloned().collect();
                    return Err(format!(
                        "unknown colorscheme '{name}' (available: auto, {})",
                        names.join(", ")
                    ));
                }
                key
            };
            save_user_change(|map| {
                map.insert("activeColorscheme".to_string(), Value::String(value));
            })?;
            let cfg = Config::load();
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
        }
        [grp, sub] if grp == "gui" && sub == "cycle-colorscheme" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let names: Vec<String> = schemes.keys().cloned().collect();
            cycle_and_print(&names, &schemes, 1, json_out)?;
        }
        [grp, sub, delta] if grp == "gui" && sub == "cycle-colorscheme" => {
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            let names: Vec<String> = schemes.keys().cloned().collect();
            let delta: i64 = delta
                .parse()
                .map_err(|_| format!("invalid cycle delta '{delta}' (expected integer)"))?;
            cycle_and_print(&names, &schemes, delta, json_out)?;
        }
        [grp, sub, value] if grp == "gui" && sub == "exit-on-idle" => {
            let enabled = parse_on_off(value, "exit-on-idle")?;
            save_user_change(|map| {
                map.insert("exitGuiOnIdle".to_string(), Value::Bool(enabled));
            })?;
            let cfg = Config::load();
            let schemes = load_theme_registry(&cfg);
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
        }
        [grp] if grp == "gui" => {
            print_gui_help();
        }
        [grp, sub] if grp == "gui" && sub == "help" => {
            print_gui_help();
        }
        [grp, sub, ..] if grp == "gui" => {
            return Err(format!(
                "unknown gui subcommand '{sub}'. Run `neoscope gui --help` for usage."
            ));
        }

        // Plugin commands (`neoscope plugin <list|install>`)
        [grp, sub] if grp == "plugin" && sub == "list" => {
            let cfg = Config::load();
            let plugins = neoscope_core::plugins::discover_plugins(&cfg);
            let theme_packs = neoscope_core::plugins::discover_theme_packs_from_plugins(&plugins);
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
        [grp, sub, src] if grp == "plugin" && sub == "install" => {
            plugin_install(src, yes, json_out)?;
        }
        [grp, sub] if grp == "plugin" && sub == "install" => {
            return Err(
                "missing plugin source. Usage: neoscope plugin install <url-or-path>".to_string(),
            );
        }
        [grp] if grp == "plugin" => {
            print_plugin_help();
        }
        [grp, sub] if grp == "plugin" && sub == "help" => {
            print_plugin_help();
        }
        [grp, sub, ..] if grp == "plugin" => {
            return Err(format!(
                "unknown plugin subcommand '{sub}'. Run `neoscope plugin --help` for usage."
            ));
        }

        // Maintenance
        [cmd] if cmd == "self-uninstall" => {
            self_uninstall(json_out, yes, remove_config, remove_plugins, remove_cache)?;
        }
        [cmd] if cmd == "upgrade" => {
            upgrade_self(json_out, yes, upgrade_force, upgrade_check, upgrade_restart)?;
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
            let pid = neoscope_core::apps::launch_entry(&entry)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(
                        &json!({"ok": true, "terminal": entry.terminal, "argv": argv, "pid": pid})
                    )
                    .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("terminal={}", entry.terminal);
                println!("argv={argv:?}");
                println!("pid={pid}");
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

        // Summary
        [] => {
            let cfg = Config::load();
            let schemes = load_builtin_themes(&neoscope_core::paths::schemes_dir());
            if json_out {
                print_summary_json(&cfg, &schemes);
            } else {
                print_summary(&cfg, &schemes);
            }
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

struct Spinner {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Spinner {
    fn start(message: &str, enabled: bool) -> Self {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let handle = if enabled {
            let stop2 = stop.clone();
            let msg = message.to_string();
            Some(std::thread::spawn(move || {
                let frames = ["|", "/", "-", "\\"];
                let mut i = 0usize;
                while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
                    eprint!("\r{} {msg}", frames[i % frames.len()]);
                    let _ = std::io::Write::flush(&mut std::io::stderr());
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    i += 1;
                }
                eprint!("\r\x1b[2K");
                let _ = std::io::Write::flush(&mut std::io::stderr());
            }))
        } else {
            None
        };
        Self { stop, handle }
    }

    fn finish(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.finish();
    }
}

fn progress_enabled(json_out: bool) -> bool {
    !json_out && std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn upgrade_self(
    json_out: bool,
    yes: bool,
    force: bool,
    check: bool,
    restart: bool,
) -> Result<(), String> {
    if check {
        return report_daemon_status(json_out);
    }
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot determine current executable: {e}"))?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);

    if let Some(pm) = detect_package_manager(&exe) {
        let msg = match pm {
            "rpm" => "Neoscope appears to be RPM-managed. Upgrade with: sudo dnf upgrade neoscope".to_string(),
            "deb" => "Neoscope appears to be DEB-managed. Upgrade with: sudo apt update && sudo apt install neoscope".to_string(),
            _ => "Neoscope appears to be package-managed. Upgrade it with your package manager.".to_string(),
        };
        if json_out {
            println!(
                "{}",
                serde_json::to_string(&json!({"ok": false, "managed_by": pm, "message": msg}))
                    .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            print_warn(&msg);
        }
        return Ok(());
    }

    let prefix = detect_installer_prefix(&exe).ok_or_else(|| {
        format!(
            "cannot confirm installer-managed install for {}. Refusing to self-upgrade.",
            exe.display()
        )
    })?;

    let repo = std::env::var("NEOSCOPE_REPO").unwrap_or_else(|_| "radvil/Neoscope".to_string());
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let temp = tempfile_dir("neoscope-upgrade")?;
    let result = upgrade_self_inner(json_out, yes, force, restart, &prefix, &repo, &api, &temp);
    let _ = std::fs::remove_dir_all(&temp);
    result
}

fn report_daemon_status(json_out: bool) -> Result<(), String> {
    let running = daemon_running();
    let pids = find_daemon_pids();
    if json_out {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ok": true,
                "daemon_running": running,
                "pids": pids,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else if running {
        println!(
            "daemon running (pids: {})",
            pids.iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    } else {
        println!("daemon not running");
    }
    Ok(())
}

fn daemon_running() -> bool {
    ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd": "ping"}),
    )
    .is_ok()
}

fn find_daemon_pids() -> Vec<u32> {
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let args: Vec<String> = cmdline
            .split(|&b| b == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).to_string())
            .collect();
        let is_neoscope = args
            .iter()
            .any(|a| a.contains("neoscope") && !a.contains("neoscope-gui"));
        let is_daemon = args
            .iter()
            .any(|a| a.split('/').next_back() == Some("daemon") || a == "daemon");
        if is_neoscope && is_daemon {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids
}

fn stop_daemon(force: bool) -> Result<(), String> {
    if !daemon_running() && find_daemon_pids().is_empty() {
        return Ok(());
    }
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "stop", "neoscope"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    for pid in find_daemon_pids() {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    for _ in 0..50 {
        if !daemon_running() && find_daemon_pids().is_empty() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if force {
        for pid in find_daemon_pids() {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
        for _ in 0..20 {
            if !daemon_running() && find_daemon_pids().is_empty() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return Ok(());
    }
    Err("daemon did not stop gracefully; re-run with --force".to_string())
}

fn restart_daemon(prefix: &std::path::Path) -> bool {
    let started = std::process::Command::new("systemctl")
        .args(["--user", "start", "neoscope"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if started {
        return true;
    }
    let bin = prefix.join("bin/neoscope");
    if bin.is_file() {
        return std::process::Command::new(bin)
            .arg("daemon")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn upgrade_self_inner(
    json_out: bool,
    yes: bool,
    force: bool,
    restart: bool,
    prefix: &std::path::Path,
    repo: &str,
    api: &str,
    temp: &std::path::Path,
) -> Result<(), String> {
    let show_progress = progress_enabled(json_out);

    let mut sp = Spinner::start("Checking latest release...", show_progress);
    let release_json = curl_get_to_string(api)?;
    sp.finish();

    let release: Value = serde_json::from_str(&release_json)
        .map_err(|e| format!("failed to parse release metadata: {e}"))?;
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let version = tag.trim_start_matches('v').to_string();
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let (tar_name, tar_url) = select_release_asset(&assets, &version, "tar.gz")?;
    let (_sha_name, sha_url) = select_release_asset(&assets, &version, "sha256")
        .or_else(|_| select_release_asset(&assets, &version, ".tar.gz.sha256"))?;

    if !json_out {
        eprintln!(
            "Latest release: {}",
            if tag.is_empty() { "(unknown)" } else { &tag }
        );
        eprintln!("Asset: {tar_name}");
        eprintln!("Install prefix: {}", prefix.display());
        print_warn("This will replace Neoscope binaries and bundled data in the install prefix. User config/plugins are kept.");
    }

    if !yes {
        if json_out {
            return Err("upgrade requires --yes when --json is set".to_string());
        }
        let confirmed = prompt_yes_no("Proceed with upgrade?", false)?;
        if !confirmed {
            print_info("upgrade cancelled.");
            println!("cancelled");
            return Ok(());
        }
    }

    let tar_path = temp.join(&tar_name);
    let sha_path = temp.join(format!("{tar_name}.sha256"));

    let mut sp = Spinner::start("Downloading release asset...", show_progress);
    curl_download(&tar_url, &tar_path)?;
    curl_download(&sha_url, &sha_path)?;
    sp.finish();

    let mut sp = Spinner::start("Verifying SHA-256 checksum...", show_progress);
    verify_sha256(&tar_path, &sha_path)?;
    sp.finish();

    let mut sp = Spinner::start("Extracting bundle...", show_progress);
    extract_tar_gz(&tar_path, temp)?;
    let root = find_extracted_bundle_root(temp)?;
    sp.finish();

    let daemon_was_running = daemon_running() || !find_daemon_pids().is_empty();
    if daemon_was_running {
        print_info("A running Neoscope daemon was detected.");
        let stop_ok = if yes {
            true
        } else {
            prompt_yes_no("Stop the running daemon before upgrading?", true)?
        };
        if !stop_ok {
            return Err(
                "upgrade needs to stop the running daemon; re-run and confirm, or stop it manually"
                    .to_string(),
            );
        }
        let mut sp = Spinner::start("Stopping daemon...", show_progress);
        let stop_res = stop_daemon(force);
        sp.finish();
        stop_res?;
    }

    let mut sp = Spinner::start("Installing bundle...", show_progress);
    install_bundle_from_dir(&root, prefix)?;
    sp.finish();

    let restarted = if daemon_was_running || restart {
        restart_daemon(prefix)
    } else {
        false
    };

    if json_out {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ok": true,
                "repo": repo,
                "tag": tag,
                "version": version,
                "asset": tar_name,
                "prefix": prefix.display().to_string(),
                "kept_config": true,
                "kept_plugins": true,
                "daemon_stopped": daemon_was_running,
                "daemon_restarted": restarted,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("Upgraded Neoscope {} in {}", tag, prefix.display());
        println!("Kept user config/plugins in ~/.config/neoscope/.");
        if restarted {
            println!("Daemon restarted.");
        } else if daemon_was_running || restart {
            print_warn("daemon could not be restarted; start it manually");
        }
    }
    Ok(())
}

fn curl_get_to_string(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: neoscope-upgrade",
        ])
        .arg(url)
        .output()
        .map_err(|e| format!("failed to run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "failed to fetch release metadata (curl exit {})",
            out.status
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("release metadata is not UTF-8: {e}"))
}

fn select_release_asset(
    assets: &[Value],
    version: &str,
    needle: &str,
) -> Result<(String, String), String> {
    // Prefer exact expected names.
    let mut candidates: Vec<(String, String)> = assets
        .iter()
        .filter_map(|a| {
            let name = a.get("name").and_then(Value::as_str)?.to_string();
            let url = a
                .get("browser_download_url")
                .and_then(Value::as_str)?
                .to_string();
            Some((name, url))
        })
        .collect();

    let version_no_v = version.trim_start_matches('v');
    let expected_tar_v = format!("neoscope-v{version_no_v}-linux-x86_64.tar.gz");
    let expected_tar = format!("neoscope-{version_no_v}-linux-x86_64.tar.gz");

    if needle == "tar.gz" {
        for want in [&expected_tar_v, &expected_tar] {
            if let Some(found) = candidates.iter().find(|(n, _)| n == want) {
                return Ok(found.clone());
            }
        }
        if let Some(found) = candidates
            .iter()
            .find(|(n, _)| n.contains("linux-x86_64") && n.ends_with(".tar.gz"))
        {
            return Ok(found.clone());
        }
        return Err("no linux-x86_64 tar.gz asset found in latest release".to_string());
    }

    // sha256
    if let Some(found) = candidates.iter().find(|(n, _)| {
        n == &format!("{expected_tar_v}.sha256") || n == &format!("{expected_tar}.sha256")
    }) {
        return Ok(found.clone());
    }
    if let Some(found) = candidates
        .iter()
        .find(|(n, _)| n.ends_with("linux-x86_64.tar.gz.sha256"))
    {
        return Ok(found.clone());
    }
    if needle == ".tar.gz.sha256" {
        if let Some(found) = candidates.iter().find(|(n, _)| n.ends_with(".sha256")) {
            return Ok(found.clone());
        }
    }
    // last resort: any sha256
    candidates.retain(|(n, _)| n.ends_with(".sha256"));
    candidates
        .pop()
        .ok_or_else(|| "no sha256 asset found in latest release".to_string())
}

fn curl_download(url: &str, out: &std::path::Path) -> Result<(), String> {
    let status = std::process::Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(out)
        .arg(url)
        .status()
        .map_err(|e| format!("failed to run curl: {e}"))?;
    if !status.success() {
        return Err(format!("failed to download {url} (curl exit {status})"));
    }
    Ok(())
}

fn verify_sha256(tar_path: &std::path::Path, sha_path: &std::path::Path) -> Result<(), String> {
    let sha_text = std::fs::read_to_string(sha_path)
        .map_err(|e| format!("cannot read {}: {e}", sha_path.display()))?;
    let expected = sha_text
        .split_whitespace()
        .next()
        .ok_or_else(|| "checksum file is empty".to_string())?
        .trim()
        .to_lowercase();
    if expected.len() < 32 {
        return Err("checksum file does not contain a valid SHA-256".to_string());
    }

    let output = std::process::Command::new("sha256sum")
        .arg(tar_path)
        .output()
        .map_err(|e| format!("failed to run sha256sum: {e}"))?;
    if !output.status.success() {
        return Err("sha256sum failed".to_string());
    }
    let actual = String::from_utf8_lossy(&output.stdout);
    let actual = actual
        .split_whitespace()
        .next()
        .ok_or_else(|| "sha256sum produced no output".to_string())?
        .trim()
        .to_lowercase();
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

fn extract_tar_gz(archive: &std::path::Path, temp: &std::path::Path) -> Result<(), String> {
    let status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(temp)
        .status()
        .map_err(|e| format!("failed to run tar: {e}"))?;
    if !status.success() {
        return Err(format!(
            "failed to extract {} (tar exit {status})",
            archive.display()
        ));
    }
    Ok(())
}

fn find_extracted_bundle_root(temp: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let mut dirs: Vec<std::path::PathBuf> = std::fs::read_dir(temp)
        .map_err(|e| format!("cannot read {}: {e}", temp.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n != "extract")
                    .unwrap_or(true)
        })
        .collect();
    dirs.sort();
    for d in &dirs {
        if d.join("lib/neoscope/neoscope").is_file() && d.join("share/neoscope/ui").is_dir() {
            return Ok(d.clone());
        }
    }
    dirs.into_iter()
        .next()
        .ok_or_else(|| "extracted bundle root not found".to_string())
}

fn install_bundle_from_dir(src: &std::path::Path, prefix: &std::path::Path) -> Result<(), String> {
    let bin_dir = prefix.join("bin");
    let lib_dir = prefix.join("lib/neoscope");
    let share_dir = prefix.join("share/neoscope");
    let systemd_user_dir = systemd_user_service_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".config/systemd/user"))
                .unwrap_or_else(|| std::path::PathBuf::from(".config/systemd/user"))
        });

    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("cannot create {}: {e}", bin_dir.display()))?;
    std::fs::create_dir_all(&lib_dir)
        .map_err(|e| format!("cannot create {}: {e}", lib_dir.display()))?;
    std::fs::create_dir_all(&share_dir)
        .map_err(|e| format!("cannot create {}: {e}", share_dir.display()))?;
    std::fs::create_dir_all(&systemd_user_dir)
        .map_err(|e| format!("cannot create {}: {e}", systemd_user_dir.display()))?;

    install_file(
        &src.join("lib/neoscope/neoscope"),
        &lib_dir.join("neoscope"),
        0o755,
    )?;
    install_file(
        &src.join("lib/neoscope/neoscope-gui"),
        &lib_dir.join("neoscope-gui"),
        0o755,
    )?;

    copy_dir_replace(&src.join("share/neoscope/ui"), &share_dir.join("ui"))?;
    copy_dir_replace(
        &src.join("share/neoscope/colorschemes"),
        &share_dir.join("colorschemes"),
    )?;
    install_file(
        &src.join("share/neoscope/config.json"),
        &share_dir.join("config.json"),
        0o644,
    )?;
    copy_dir_replace(
        &src.join("share/neoscope/extras"),
        &share_dir.join("extras"),
    )?;
    if src.join("share/neoscope/systemd/user").is_dir() {
        copy_dir_replace(
            &src.join("share/neoscope/systemd/user"),
            &share_dir.join("systemd/user"),
        )?;
    }

    let neoscope_wrapper = format!("#!/usr/bin/env bash\nset -euo pipefail\nPREFIX=\"${{NEOSCOPE_PREFIX:-{}}}\"\nexport NEO_SCOPE_UI_DIR=\"${{NEO_SCOPE_UI_DIR:-$PREFIX/share/neoscope/ui}}\"\nexport NEO_SCOPE_DIR=\"${{NEO_SCOPE_DIR:-$PREFIX/share/neoscope}}\"\nexport NEO_SCOPE_EXTRAS_DIR=\"${{NEO_SCOPE_EXTRAS_DIR:-$PREFIX/share/neoscope/extras}}\"\nexec \"$PREFIX/lib/neoscope/neoscope\" \"$@\"\n", prefix.display());
    let gui_wrapper = format!("#!/usr/bin/env bash\nset -euo pipefail\nPREFIX=\"${{NEOSCOPE_PREFIX:-{}}}\"\nexport NEO_SCOPE_UI_DIR=\"${{NEO_SCOPE_UI_DIR:-$PREFIX/share/neoscope/ui}}\"\nexport NEO_SCOPE_DIR=\"${{NEO_SCOPE_DIR:-$PREFIX/share/neoscope}}\"\nexport NEO_SCOPE_EXTRAS_DIR=\"${{NEO_SCOPE_EXTRAS_DIR:-$PREFIX/share/neoscope/extras}}\"\nexec \"$PREFIX/lib/neoscope/neoscope-gui\" \"$@\"\n", prefix.display());
    write_executable(&bin_dir.join("neoscope"), &neoscope_wrapper)?;
    write_executable(&bin_dir.join("neoscope-gui"), &gui_wrapper)?;

    let service = render_systemd_user_service(&bin_dir);
    std::fs::write(systemd_user_service_path(), service)
        .map_err(|e| format!("cannot write systemd service: {e}"))?;
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let is_enabled = std::process::Command::new("systemctl")
        .args(["--user", "is-enabled", "--quiet", "neoscope.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if is_enabled {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "reenable", "neoscope.service"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    Ok(())
}

fn install_file(src: &std::path::Path, dst: &std::path::Path, mode: u32) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let tmp_name = format!(
        ".{}-{}-{nanos}.tmp",
        dst.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("neoscope"),
        std::process::id()
    );
    let tmp = dst
        .parent()
        .map(|p| p.join(&tmp_name))
        .unwrap_or_else(|| std::path::PathBuf::from(&tmp_name));
    std::fs::copy(src, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot stage {} -> {}: {e}", src.display(), dst.display())
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = mode;
    if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot replace {}: {e}", dst.display()));
    }
    Ok(())
}

fn write_executable(path: &std::path::Path, content: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

fn copy_dir_replace(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    if dst.exists() {
        std::fs::remove_dir_all(dst)
            .map_err(|e| format!("cannot remove {}: {e}", dst.display()))?;
    }
    copy_dir_recursive(src, dst)
}

fn self_uninstall(
    json_out: bool,
    yes: bool,
    remove_config: bool,
    remove_plugins: bool,
    remove_cache: bool,
) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot determine current executable: {e}"))?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);

    if let Some(pm) = detect_package_manager(&exe) {
        let msg = match pm {
            "rpm" => "Neoscope appears to be RPM-managed. Remove it with: sudo dnf remove neoscope"
                .to_string(),
            "deb" => "Neoscope appears to be DEB-managed. Remove it with: sudo apt remove neoscope"
                .to_string(),
            _ => "Neoscope appears to be package-managed. Remove it with your package manager."
                .to_string(),
        };
        if json_out {
            println!(
                "{}",
                serde_json::to_string(&json!({"ok": false, "managed_by": pm, "message": msg}))
                    .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            print_warn(&msg);
        }
        return Ok(());
    }

    let prefix = detect_installer_prefix(&exe).ok_or_else(|| {
        format!(
            "cannot confirm installer-managed install for {}. Refusing to delete files automatically. Remove the install prefix manually.",
            exe.display()
        )
    })?;

    let config_path = neoscope_core::paths::config_path();
    let plugins_dir = neoscope_core::paths::user_plugins_dir();
    let cache_dir = xdg_cache_neoscope_dir();
    let service_path = systemd_user_service_path();

    let mut remove_config = remove_config;
    let mut remove_plugins = remove_plugins;
    let mut remove_cache = remove_cache;

    if !yes {
        eprintln!("Detected installer-managed install:");
        eprintln!("  executable: {}", exe.display());
        eprintln!("  prefix: {}", prefix.display());
        eprintln!("This will remove Neoscope binaries/data under that prefix.");
        eprintln!("User config/plugins are kept by default.");
        if !remove_config {
            remove_config =
                prompt_yes_no(&format!("Remove config {}?", config_path.display()), false)?;
        }
        if !remove_plugins {
            remove_plugins = prompt_yes_no(
                &format!("Remove user plugins {}?", plugins_dir.display()),
                false,
            )?;
        }
        if !remove_cache {
            remove_cache = prompt_yes_no(&format!("Remove cache {}?", cache_dir.display()), false)?;
        }
        let confirmed = prompt_yes_no("Proceed with uninstall?", false)?;
        if !confirmed {
            print_info("self-uninstall cancelled.");
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string(&json!({"ok": false, "cancelled": true}))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("cancelled");
            }
            return Ok(());
        }
    }

    // Best-effort stop/disable service.
    if service_path.exists() {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "disable", "--now", "neoscope.service"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    let mut removed: Vec<String> = Vec::new();
    for p in installer_managed_paths(&prefix, &service_path) {
        if p.exists() {
            remove_path(&p)?;
            removed.push(p.display().to_string());
        }
    }

    // Reload systemd user daemon after unit removal.
    if !service_path.exists() {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    let mut removed_optional: Vec<String> = Vec::new();
    if remove_config && config_path.exists() {
        remove_path(&config_path)?;
        removed_optional.push(config_path.display().to_string());
        // remove empty config dir
        if let Some(parent) = config_path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
    if remove_plugins && plugins_dir.exists() {
        remove_path(&plugins_dir)?;
        removed_optional.push(plugins_dir.display().to_string());
    }
    if remove_cache && cache_dir.exists() {
        remove_path(&cache_dir)?;
        removed_optional.push(cache_dir.display().to_string());
    }

    if json_out {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ok": true,
                "prefix": prefix.display().to_string(),
                "removed": removed,
                "removed_optional": removed_optional,
                "kept_config": !remove_config,
                "kept_plugins": !remove_plugins,
                "kept_cache": !remove_cache,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("Neoscope uninstalled from {}", prefix.display());
        if !removed_optional.is_empty() {
            println!("Removed optional: {}", removed_optional.len());
        }
        if !remove_config {
            println!("Kept config: {}", config_path.display());
        }
        if !remove_plugins {
            println!("Kept plugins: {}", plugins_dir.display());
        }
        if !remove_cache {
            println!("Kept cache: {}", cache_dir.display());
        }
    }
    Ok(())
}

fn detect_package_manager(exe: &std::path::Path) -> Option<&'static str> {
    let s = exe.to_string_lossy();
    // system package locations
    if s.starts_with("/usr/bin/")
        || s.starts_with("/usr/lib/neoscope/")
        || s.starts_with("/usr/lib64/neoscope/")
    {
        // try to identify package manager
        let dpkg = std::process::Command::new("dpkg-query")
            .args(["-S"])
            .arg(exe)
            .output();
        if let Ok(out) = dpkg {
            if out.status.success() {
                return Some("deb");
            }
        }
        let rpm = std::process::Command::new("rpm")
            .args(["-qf"])
            .arg(exe)
            .output();
        if let Ok(out) = rpm {
            if out.status.success() {
                return Some("rpm");
            }
        }
        return Some("system");
    }
    None
}

fn detect_installer_prefix(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    // real binary: <prefix>/lib/neoscope/neoscope
    if exe.file_name().and_then(|n| n.to_str()) == Some("neoscope") {
        if let Some(lib_dir) = exe.parent() {
            if lib_dir.file_name().and_then(|n| n.to_str()) == Some("neoscope") {
                if let Some(lib) = lib_dir.parent() {
                    if lib.file_name().and_then(|n| n.to_str()) == Some("lib") {
                        if let Some(prefix) = lib.parent() {
                            return Some(prefix.to_path_buf());
                        }
                    }
                }
            }
            // wrapper: <prefix>/bin/neoscope
            if lib_dir.file_name().and_then(|n| n.to_str()) == Some("bin") {
                if let Some(prefix) = lib_dir.parent() {
                    return Some(prefix.to_path_buf());
                }
            }
        }
    }
    None
}

fn installer_managed_paths(
    prefix: &std::path::Path,
    service_path: &std::path::Path,
) -> Vec<std::path::PathBuf> {
    vec![
        prefix.join("bin/neoscope"),
        prefix.join("bin/neoscope-gui"),
        prefix.join("lib/neoscope"),
        prefix.join("share/neoscope"),
        service_path.to_path_buf(),
    ]
}

fn systemd_user_service_path() -> std::path::PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return std::path::PathBuf::from(xdg).join("systemd/user/neoscope.service");
    }
    match std::env::var_os("HOME") {
        Some(home) => std::path::PathBuf::from(home).join(".config/systemd/user/neoscope.service"),
        None => std::path::PathBuf::from(".config/systemd/user/neoscope.service"),
    }
}

fn xdg_cache_neoscope_dir() -> std::path::PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return std::path::PathBuf::from(xdg).join("neoscope");
    }
    match std::env::var_os("HOME") {
        Some(home) => std::path::PathBuf::from(home).join(".cache/neoscope"),
        None => std::path::PathBuf::from(".cache/neoscope"),
    }
}

fn remove_path(path: &std::path::Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if meta.file_type().is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| format!("cannot remove {}: {e}", path.display()))
    } else {
        std::fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", path.display()))
    }
}

fn prompt_yes_no(question: &str, default_yes: bool) -> Result<bool, String> {
    let suffix = if default_yes { "[Y/n]" } else { "[y/N]" };
    eprint!("{question} {suffix}: ");
    use std::io::Write as _;
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("failed to read confirmation: {e}"))?;
    let answer = line.trim().to_lowercase();
    if answer.is_empty() {
        return Ok(default_yes);
    }
    Ok(answer == "y" || answer == "yes")
}

fn plugin_install(src: &str, yes: bool, json_out: bool) -> Result<(), String> {
    let temp = tempfile_dir("neoscope-plugin-install")?;
    let result = plugin_install_inner(src, yes, json_out, &temp);
    let _ = std::fs::remove_dir_all(&temp);
    result
}

fn plugin_install_inner(
    src: &str,
    yes: bool,
    json_out: bool,
    temp: &std::path::Path,
) -> Result<(), String> {
    let (source_dir, source_label, _temp_guard) = resolve_plugin_source(src, temp)?;

    let manifest_path = source_dir.join("plugin.json");
    if !manifest_path.is_file() {
        return Err(format!(
            "plugin source has no plugin.json: {}",
            source_dir.display()
        ));
    }
    let (id, name, version) = read_plugin_manifest_meta(&manifest_path)?;
    let target = neoscope_core::paths::user_plugins_dir().join(&id);

    print_warn(&format!(
        "Plugins run with your full user rights. Only install plugins you trust (source: {}).",
        source_label
    ));
    eprintln!("Plugin: {name} (id={id}, version={version})");
    eprintln!("Source: {}", source_dir.display());
    eprintln!("Target: {}", target.display());

    let confirmed = if yes {
        true
    } else {
        eprint!("Install this plugin? [y/N]: ");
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
        print_info("plugin install cancelled.");
        if json_out {
            println!(
                "{}",
                serde_json::to_string(&json!({
                    "ok": false,
                    "cancelled": true,
                    "id": id,
                    "name": name,
                    "version": version,
                    "source": source_label,
                    "target": target.display().to_string(),
                }))
                .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            println!("cancelled");
        }
        return Ok(());
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }

    let staging = target.with_extension("installing");
    if staging.exists() {
        std::fs::remove_dir_all(&staging)
            .map_err(|e| format!("cannot clean {}: {e}", staging.display()))?;
    }
    copy_dir_recursive(&source_dir, &staging)?;

    // Basic sanity check after copy.
    if !staging.join("plugin.json").is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("installed copy is missing plugin.json".to_string());
    }

    let backup = target.with_extension("bak");
    let had_existing = target.exists();
    if had_existing {
        if backup.exists() {
            std::fs::remove_dir_all(&backup)
                .map_err(|e| format!("cannot remove old backup {}: {e}", backup.display()))?;
        }
        std::fs::rename(&target, &backup)
            .map_err(|e| format!("cannot replace {}: {e}", target.display()))?;
    }
    if let Err(e) = std::fs::rename(&staging, &target) {
        // Best-effort rollback.
        if had_existing && backup.exists() {
            let _ = std::fs::rename(&backup, &target);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!(
            "cannot install plugin to {}: {e}",
            target.display()
        ));
    }
    if backup.exists() {
        let _ = std::fs::remove_dir_all(&backup);
    }

    if json_out {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ok": true,
                "id": id,
                "name": name,
                "version": version,
                "source": source_label,
                "target": target.display().to_string(),
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("Installed plugin {name} ({id}) to {}", target.display());
    }
    Ok(())
}

fn read_plugin_manifest_meta(path: &std::path::Path) -> Result<(String, String, String), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("invalid plugin.json: {e}"))?;
    let obj = v
        .as_object()
        .ok_or_else(|| "invalid plugin.json: expected object".to_string())?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "invalid plugin.json: missing string 'id'".to_string())?
        .to_string();
    if !is_safe_plugin_id(&id) {
        return Err(format!(
            "invalid plugin id '{id}' (allowed: letters, numbers, . _ -)"
        ));
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("0.0.0")
        .to_string();
    Ok((id, name, version))
}

fn is_safe_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && !id.chars().all(|c| c == '.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn resolve_plugin_source(
    src: &str,
    temp: &std::path::Path,
) -> Result<(std::path::PathBuf, String, Option<std::path::PathBuf>), String> {
    let src_trimmed = src.trim();
    if src_trimmed.starts_with("http://") || src_trimmed.starts_with("https://") {
        let archive = download_plugin_url(src_trimmed, temp)?;
        let dir = extract_plugin_archive(&archive, temp)?;
        return Ok((dir, src_trimmed.to_string(), Some(temp.to_path_buf())));
    }

    let path = std::path::PathBuf::from(src_trimmed);
    if !path.exists() {
        return Err(format!("plugin source not found: {}", path.display()));
    }
    if path.is_dir() {
        return Ok((path, src_trimmed.to_string(), None));
    }
    if path.is_file() {
        if path.file_name().and_then(|n| n.to_str()) == Some("plugin.json") {
            let parent = path
                .parent()
                .ok_or_else(|| "plugin.json has no parent directory".to_string())?;
            return Ok((parent.to_path_buf(), src_trimmed.to_string(), None));
        }
        if is_archive_path(&path) {
            let dir = extract_plugin_archive(&path, temp)?;
            return Ok((dir, src_trimmed.to_string(), Some(temp.to_path_buf())));
        }
        return Err(format!(
            "unsupported plugin source file: {} (expected plugin dir, plugin.json, or .tar.gz/.tgz/.zip)",
            path.display()
        ));
    }
    Err(format!("unsupported plugin source: {}", path.display()))
}

fn is_archive_path(path: &std::path::Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".tar.gz") || name.ends_with(".tgz") || name.ends_with(".zip")
}

fn download_plugin_url(url: &str, temp: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let lower = url.to_lowercase();
    let file_name = if lower.ends_with(".zip") {
        "plugin.zip"
    } else if lower.ends_with(".tgz") {
        "plugin.tgz"
    } else {
        "plugin.tar.gz"
    };
    let out = temp.join(file_name);
    let status = std::process::Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&out)
        .arg(url)
        .status()
        .map_err(|e| format!("failed to run curl: {e}"))?;
    if !status.success() {
        return Err(format!(
            "failed to download plugin URL (curl exit {status})"
        ));
    }
    Ok(out)
}

fn extract_plugin_archive(
    archive: &std::path::Path,
    temp: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let extract_dir = temp.join("extract");
    std::fs::create_dir_all(&extract_dir)
        .map_err(|e| format!("cannot create {}: {e}", extract_dir.display()))?;
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let status = if name.ends_with(".zip") {
        std::process::Command::new("unzip")
            .arg("-q")
            .arg(archive)
            .arg("-d")
            .arg(&extract_dir)
            .status()
            .map_err(|e| format!("failed to run unzip: {e}"))?
    } else {
        std::process::Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(&extract_dir)
            .status()
            .map_err(|e| format!("failed to run tar: {e}"))?
    };
    if !status.success() {
        return Err(format!("failed to extract plugin archive (exit {status})"));
    }
    find_plugin_root(&extract_dir)
}

fn find_plugin_root(extract_dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let direct = extract_dir.join("plugin.json");
    if direct.is_file() {
        return Ok(extract_dir.to_path_buf());
    }
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    let mut stack = vec![extract_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd =
            std::fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                stack.push(p.clone());
            } else if p.file_name().and_then(|n| n.to_str()) == Some("plugin.json") {
                if let Some(parent) = p.parent() {
                    candidates.push(parent.to_path_buf());
                }
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    match candidates.len() {
        1 => Ok(candidates.remove(0)),
        0 => Err("archive does not contain a plugin.json".to_string()),
        _ => Err(
            "archive contains multiple plugin.json files; provide a plugin directory/archive with a single plugin".to_string(),
        ),
    }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    let rd = std::fs::read_dir(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    for ent in rd.flatten() {
        let p = ent.path();
        let name = ent.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str == ".git" || name_str == "target" {
            continue;
        }
        let to = dst.join(&name);
        let meta = std::fs::symlink_metadata(&p)
            .map_err(|e| format!("cannot stat {}: {e}", p.display()))?;
        let ft = meta.file_type();
        if ft.is_dir() {
            copy_dir_recursive(&p, &to)?;
        } else if ft.is_file() {
            std::fs::copy(&p, &to).map_err(|e| format!("cannot copy {}: {e}", p.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = meta.permissions().mode();
                let _ = std::fs::set_permissions(&to, std::fs::Permissions::from_mode(mode));
            }
        } else if ft.is_symlink() {
            // Preserve symlink target where possible.
            #[cfg(unix)]
            {
                let target = std::fs::read_link(&p)
                    .map_err(|e| format!("cannot read symlink {}: {e}", p.display()))?;
                std::os::unix::fs::symlink(&target, &to)
                    .map_err(|e| format!("cannot create symlink {}: {e}", to.display()))?;
            }
            #[cfg(not(unix))]
            {
                std::fs::copy(&p, &to).map_err(|e| format!("cannot copy {}: {e}", p.display()))?;
            }
        }
    }
    Ok(())
}

fn tempfile_dir(prefix: &str) -> Result<std::path::PathBuf, String> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for i in 0..100u32 {
        let p = base.join(format!("{prefix}-{pid}-{i}"));
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot create temp dir {}: {e}", p.display())),
        }
    }
    Err("cannot create temp dir for plugin install".to_string())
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
    use std::io::Write as _;
    // IPC responses are JSON already; --json keeps machine output stable.
    let line = serde_json::to_string(resp).unwrap_or_else(|_| "{}".to_string());
    let mut out = std::io::stdout().lock();
    if let Err(e) = writeln!(out, "{line}").and_then(|()| out.flush()) {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            eprintln!("error: failed to write stdout: {e}");
        }
    }
}

fn ensure_ok_response(resp: &Value) -> Result<(), String> {
    let top_ok = resp.get("ok").and_then(Value::as_bool) == Some(true);
    let inner_ok = resp
        .get("result")
        .and_then(|r| r.get("ok"))
        .and_then(Value::as_bool)
        != Some(false);
    if top_ok && inner_ok {
        return Ok(());
    }
    let msg = resp
        .get("error")
        .and_then(Value::as_str)
        .or_else(|| {
            resp.get("result")
                .and_then(|r| r.get("error"))
                .and_then(Value::as_str)
        })
        .filter(|s| !s.is_empty())
        .unwrap_or("command failed")
        .to_string();
    Err(msg)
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

fn print_version(json_out: bool) {
    let version = env!("CARGO_PKG_VERSION");
    if json_out {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ok": true,
                "name": neoscope_core::PROGRAM_NAME,
                "version": version,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("{} {version}", neoscope_core::PROGRAM_NAME);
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
    println!("  daemon <subcommand>            Manage daemon (start, status, reload, clear-cache, search, run, launch-exec)");
    println!("  gui <subcommand>               Control GUI & appearance (open, toggle, hide, flush, buffer-key,");
    println!("                                   list-colorschemes, set-colorscheme, cycle-colorscheme, exit-on-idle)");
    println!("  plugin <subcommand>            Manage plugins (list, install)");
    println!("  upgrade                        Check latest release, verify SHA-256, install prebuilt bundle");
    println!("  self-uninstall                 Remove installer-managed install (default: keep config/plugins)");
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
    println!(
        "  --remove-config                self-uninstall: remove ~/.config/neoscope/config.json"
    );
    println!("  --remove-plugins               self-uninstall: remove ~/.config/neoscope/plugins/");
    println!("  --remove-cache                 self-uninstall: remove ~/.cache/neoscope/");
    println!("  --force                        upgrade: force-stop a running daemon");
    println!("  --check                        upgrade: report daemon status only");
    println!("  --restart                      upgrade: restart daemon after upgrade");
    println!("  -V, --version                  Show version");
    println!("  -h, --help                     Show this help");
}

fn print_daemon_help() {
    println!("Usage: neoscope [--json] daemon <subcommand>");
    println!();
    println!("Subcommands:");
    println!("  start                          Run the daemon (foreground)");
    println!("  status                         Check daemon status");
    println!("  reload                         Reload daemon config/plugins");
    println!("  clear-cache [--yes]            Clear plugin caches (prompts unless --yes)");
    println!("  search <query>                 Search via daemon");
    println!("  run <plugin> <id> [--yes]      Run a plugin action by id (prompts if dangerous)");
    println!("  launch-exec <exec>             Launch desktop exec string");
}

fn print_gui_help() {
    println!("Usage: neoscope [--json] gui <subcommand>");
    println!();
    println!("Subcommands:");
    println!("  open [text]                    Open launcher (optional seed text)");
    println!("  toggle [text]                  Toggle launcher (optional seed text)");
    println!("  hide                           Hide launcher");
    println!("  flush                          Flush pending input buffer");
    println!("  buffer-key <key>               Send one buffered key");
    println!("  list-colorschemes              List available colorschemes");
    println!(
        "  set-colorscheme <name|auto>    Set active colorscheme (or 'auto' to follow system)"
    );
    println!("  cycle-colorscheme [delta]      Cycle colorscheme");
    println!(
        "  exit-on-idle on|off            Enable/disable exiting hidden GUI after idle timeout"
    );
}

fn print_plugin_help() {
    println!("Usage: neoscope [--json] plugin <subcommand>");
    println!();
    println!("Subcommands:");
    println!("  list                           List discovered plugins and theme packs");
    println!(
        "  install <url-or-path>          Install plugin into ~/.config/neoscope/plugins/<id>/"
    );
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
    let apps = neoscope_core::apps::count_desktop_apps();
    json!({
        "ok": true,
        "name": neoscope_core::PROGRAM_NAME,
        "config": {
            "activeColorscheme": cfg.active_colorscheme,
            "exitGuiOnIdle": cfg.exit_gui_on_idle,
            "guiIdleTimeoutMs": cfg.gui_idle_timeout_ms,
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
        "apps": apps,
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
        "config: activeColorscheme={} exitGuiOnIdle={} guiIdleTimeoutMs={} bufferTimeoutMs={} searchDebounceMs={} maxResults={} maxVisibleRows={} searchPosition={} plugins={} extraKeys={}",
        cfg.active_colorscheme,
        cfg.exit_gui_on_idle,
        cfg.gui_idle_timeout_ms,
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

fn parse_on_off(value: &str, command_name: &str) -> Result<bool, String> {
    match value.to_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => Err(format!(
            "invalid {command_name} value '{value}' (use: on|off)"
        )),
    }
}

const SYSTEMD_SERVICE_TEMPLATE: &str =
    include_str!("../../../../assets/systemd/user/neoscope.service");

fn render_systemd_user_service(bin_dir: &std::path::Path) -> String {
    let exec_line = format!("ExecStart={}/neoscope daemon start", bin_dir.display());
    let mut out = String::new();
    for line in SYSTEMD_SERVICE_TEMPLATE.lines() {
        if line.starts_with("ExecStart=") {
            out.push_str(&exec_line);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize_unit_without_exec_start(unit: &str) -> Vec<String> {
        unit.lines()
            .map(str::trim_end)
            .filter(|line| !line.starts_with("ExecStart="))
            .map(ToOwned::to_owned)
            .collect()
    }

    #[test]
    fn systemd_unit_requires_graphical_session_and_is_single_source_of_truth() {
        assert!(SYSTEMD_SERVICE_TEMPLATE.contains("PartOf=graphical-session.target"));
        assert!(SYSTEMD_SERVICE_TEMPLATE.contains("After=graphical-session.target"));
        assert!(SYSTEMD_SERVICE_TEMPLATE.contains("WantedBy=graphical-session.target"));
        assert!(!SYSTEMD_SERVICE_TEMPLATE.contains("WantedBy=default.target"));

        let rendered = render_systemd_user_service(std::path::Path::new("/usr/bin"));
        assert!(rendered.contains("ExecStart=/usr/bin/neoscope daemon start\n"));
        assert_eq!(
            normalize_unit_without_exec_start(&rendered),
            normalize_unit_without_exec_start(SYSTEMD_SERVICE_TEMPLATE)
        );

        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("repo root");

        let install_sh = std::fs::read_to_string(repo_root.join("install.sh")).unwrap();
        assert!(install_sh.contains("share/neoscope/systemd/user/neoscope.service"));
        assert!(!install_sh.contains("WantedBy=default.target"));
        assert!(!install_sh.contains("cat > \"$SYSTEMD_USER_DIR/neoscope.service\""));

        let rpm_spec =
            std::fs::read_to_string(repo_root.join("packaging/rpm/neoscope.spec")).unwrap();
        assert!(rpm_spec.contains("assets/systemd/user/neoscope.service"));
        assert!(!rpm_spec.contains("WantedBy=default.target"));

        let deb_rules =
            std::fs::read_to_string(repo_root.join("packaging/deb/debian/rules")).unwrap();
        assert!(deb_rules.contains("assets/systemd/user/neoscope.service"));
        assert!(!deb_rules.contains("WantedBy=default.target"));
    }

    #[test]
    fn ensure_ok_response_rejects_outer_and_inner_failures() {
        assert!(ensure_ok_response(&json!({"ok": true, "result": {"ok": true}})).is_ok());
        assert!(ensure_ok_response(&json!({"ok": true, "result": {"effects": []}})).is_ok());

        let outer_err = ensure_ok_response(&json!({"ok": false, "error": "boom"})).unwrap_err();
        assert_eq!(outer_err, "boom");

        let inner_err =
            ensure_ok_response(&json!({"ok": true, "result": {"ok": false, "error": "inner"}}))
                .unwrap_err();
        assert_eq!(inner_err, "inner");
    }
}
