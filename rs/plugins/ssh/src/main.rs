use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
struct SshHost {
    alias: String,
    hostname: String,
    user: String,
    port: String,
    identities: Vec<String>,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    cache_at: Option<Instant>,
    hosts: Vec<SshHost>,
}

fn main() {
    let mut state = State::default();
    run_plugin(|req| handle(req, &mut state));
}

fn handle(req: &Request, state: &mut State) -> Response {
    state.command_remainder = req
        .params
        .get("remainder")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    if let Some(arr) = req.params.get("prefixes").and_then(Value::as_array) {
        state.prefixes = arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
    }
    match req.method.as_str() {
        "init" => {
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            state.cache_at = None;
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            Response::ok(req.id, json!({"items": search(query, state)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Response::ok(req.id, json!({"ok": activate(&payload, secondary)}))
        }
        "clear_cache" => {
            state.cache_at = None;
            Response::ok(req.id, json!({"cleared": true}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.to_string());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes)
}

fn config_path(options: &Value) -> PathBuf {
    if let Some(path) = options.get("config").and_then(Value::as_str) {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".ssh").join("config")
}

fn refresh_cache(state: &mut State) {
    if let Some(at) = state.cache_at {
        if at.elapsed() < Duration::from_secs(2) {
            return;
        }
    }
    let path = config_path(&state.options);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    state.hosts = parse_ssh_config(&text);
    state.cache_at = Some(Instant::now());
}

fn ssh_agent_fingerprints() -> Vec<String> {
    Command::new("ssh-add")
        .arg("-l")
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).to_string())
            } else {
                None
            }
        })
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            line.split_whitespace()
                .find(|tok| tok.starts_with("SHA256:") || tok.contains(':'))
                .map(|s| s.to_string())
        })
        .collect()
}

fn identity_fingerprint(path: &str) -> Option<String> {
    let try_path = |p: &str| -> Option<String> {
        Command::new("ssh-keygen")
            .args(["-lf", p])
            .output()
            .ok()
            .and_then(|o| {
                if !o.status.success() {
                    return None;
                }
                let out = String::from_utf8_lossy(&o.stdout);
                out.split_whitespace()
                    .find(|tok| tok.starts_with("SHA256:") || tok.contains(':'))
                    .map(|s| s.to_string())
            })
    };
    try_path(path).or_else(|| {
        if path.ends_with(".pub") {
            None
        } else {
            try_path(&format!("{path}.pub"))
        }
    })
}

fn host_has_active_key(host: &SshHost, agent_fps: &[String], home: &str) -> bool {
    if agent_fps.is_empty() || host.identities.is_empty() {
        return false;
    }
    host.identities.iter().any(|id| {
        let expanded = expand_identity_path(id.trim(), home);
        if expanded.is_empty() {
            return false;
        }
        identity_fingerprint(&expanded)
            .map(|fp| agent_fps.iter().any(|a| a == &fp))
            .unwrap_or(false)
    })
}

fn search(query: &str, state: &mut State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
        return vec![];
    };
    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(8)
        .max(1) as usize;
    refresh_cache(state);
    let agent_fps = ssh_agent_fingerprints();
    let home = home_dir();
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    let mut out = Vec::new();
    for host in &state.hosts {
        if out.len() >= limit {
            break;
        }
        let hay = format!(
            "{} {} {}",
            host.alias.to_lowercase(),
            host.hostname.to_lowercase(),
            host.user.to_lowercase()
        );
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let active = host_has_active_key(host, &agent_fps, &home);
        out.push(row_for(host, active));
    }
    out
}

fn target_string(host: &SshHost) -> String {
    let mut target = String::new();
    if !host.user.is_empty() {
        target.push_str(&host.user);
        target.push('@');
    }
    target.push_str(&host.hostname);
    if !host.port.is_empty() {
        target.push(':');
        target.push_str(&host.port);
    }
    target
}

fn row_for(host: &SshHost, active: bool) -> Value {
    let mut row = json!({
        "kind": "ssh",
        "plugin": "ssh",
        "provider": "ssh",
        "title": host.alias,
        "subtitle": format!("{} · Enter: ssh-add · Alt+Enter: copy", target_string(host)),
        "icon": "ssh.svg",
        "searchBarIcon": "ssh.svg",
        "uiSlot": "",
        "payload": {
            "alias": host.alias,
            "hostname": host.hostname,
            "user": host.user,
            "port": host.port,
            "identities": host.identities,
        }
    });
    if active {
        row["badges"] = json!(["active"]);
    }
    row
}

fn is_pattern(alias: &str) -> bool {
    alias.contains('*') || alias.contains('?') || alias.starts_with('!')
}

fn is_ignored_host(alias: &str) -> bool {
    matches!(alias.trim().to_ascii_lowercase().as_str(), "github.com")
}

fn parse_ssh_config(text: &str) -> Vec<SshHost> {
    let mut hosts: Vec<SshHost> = Vec::new();
    let mut aliases: Vec<String> = Vec::new();
    let mut hostname = String::new();
    let mut user = String::new();
    let mut port = String::new();
    let mut identities: Vec<String> = Vec::new();

    let flush = |aliases: &mut Vec<String>,
                 hostname: &mut String,
                 user: &mut String,
                 port: &mut String,
                 identities: &mut Vec<String>,
                 hosts: &mut Vec<SshHost>| {
        if !aliases.is_empty() {
            let host = if hostname.is_empty() {
                aliases[0].clone()
            } else {
                hostname.clone()
            };
            for alias in aliases.iter() {
                if is_ignored_host(alias) {
                    continue;
                }
                hosts.push(SshHost {
                    alias: alias.clone(),
                    hostname: host.clone(),
                    user: user.clone(),
                    port: port.clone(),
                    identities: identities.clone(),
                });
            }
        }
        aliases.clear();
        hostname.clear();
        user.clear();
        port.clear();
        identities.clear();
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Reject `Key=Value` form only if it leaves the keyword with `=`.
        let (key, value) = match line.split_once(char::is_whitespace) {
            Some((k, v)) => (k.to_lowercase(), v.trim()),
            None => (line.to_lowercase(), ""),
        };
        match key.as_str() {
            "host" => {
                flush(
                    &mut aliases,
                    &mut hostname,
                    &mut user,
                    &mut port,
                    &mut identities,
                    &mut hosts,
                );
                for alias in value.split_whitespace() {
                    if !is_pattern(alias) {
                        aliases.push(alias.to_string());
                    }
                }
            }
            "hostname" if !aliases.is_empty() && hostname.is_empty() => {
                hostname = value.to_string();
            }
            "user" if !aliases.is_empty() && user.is_empty() => {
                user = value.to_string();
            }
            "port" if !aliases.is_empty() && port.is_empty() => {
                port = value.to_string();
            }
            "identityfile" if !aliases.is_empty() && !value.is_empty() => {
                identities.push(value.to_string());
            }
            _ => {}
        }
    }
    flush(
        &mut aliases,
        &mut hostname,
        &mut user,
        &mut port,
        &mut identities,
        &mut hosts,
    );
    hosts
}

fn which(bin: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let c = dir.join(bin);
        if c.is_file() {
            return Some(c.to_string_lossy().to_string());
        }
    }
    None
}

fn shell_split_like(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => quote = Some(c),
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn terminal_argv(command: &[String]) -> Option<Vec<String>> {
    if let Some(kitty) = which("kitty") {
        let mut argv = vec![kitty];
        argv.extend(command.iter().cloned());
        return Some(argv);
    }
    if let Ok(terminal) = std::env::var("TERMINAL") {
        let base = shell_split_like(&terminal);
        if !base.is_empty() {
            let mut argv = base;
            argv.push("-e".to_string());
            argv.extend(command.iter().cloned());
            return Some(argv);
        }
    }
    if let Some(xdg) = which("xdg-terminal-exec") {
        let mut argv = vec![xdg];
        argv.extend(command.iter().cloned());
        return Some(argv);
    }
    None
}

/// Expand a leading `~/` (or lone `~`) in an IdentityFile path.
fn expand_identity_path(path: &str, home: &str) -> String {
    if path == "~" {
        return home.to_string();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if home.is_empty() {
            return path.to_string();
        }
        return format!("{home}/{rest}");
    }
    path.to_string()
}

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_default()
}

/// `ssh-add` argv for the host's identities (expanded); bare `ssh-add`
/// (all default identities) when the host declares none.
fn ssh_add_argv(identities: &[String], home: &str) -> Vec<String> {
    let mut argv = vec!["ssh-add".to_string()];
    for id in identities {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            argv.push(expand_identity_path(trimmed, home));
        }
    }
    argv
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Terminal fallback wrapper: run ssh-add, close the terminal on
/// success, stay open in a shell on failure so the error is readable.
fn terminal_wrapper_argv(identities: &[String], home: &str) -> Vec<String> {
    let argv = ssh_add_argv(identities, home);
    let joined = argv
        .iter()
        .map(|a| shell_quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!("{joined} && exit 0; echo ssh-add failed; exec \"${{SHELL:-/bin/sh}}\"");
    vec!["sh".to_string(), "-c".to_string(), script]
}

/// KDE askpass first (`ksshaskpass`), then `$SSH_ASKPASS`, then
/// `ssh-askpass`. `which_fn` injected for tests.
fn find_askpass<F: Fn(&str) -> Option<String>>(
    env_askpass: Option<&str>,
    which_fn: &F,
) -> Option<String> {
    if let Some(p) = which_fn("ksshaskpass") {
        return Some(p);
    }
    if let Some(p) = env_askpass.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(p.to_string());
    }
    which_fn("ssh-askpass")
}

fn find_askpass_env() -> Option<String> {
    find_askpass(std::env::var("SSH_ASKPASS").ok().as_deref(), &which)
}

fn spawn_detached(argv: &[String], envs: &[(&str, &str)]) -> bool {
    let Some((prog, rest)) = argv.split_first() else {
        return false;
    };
    let mut cmd = Command::new(prog);
    cmd.args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.spawn().is_ok()
}

/// Run ssh-add for `identities`: via the KDE askpass when available
/// (no terminal), otherwise in a new default-terminal instance that
/// closes itself on success.
fn run_ssh_add(identities: &[String]) -> bool {
    let home = home_dir();
    if let Some(askpass) = find_askpass_env() {
        let argv = ssh_add_argv(identities, &home);
        let askpass = askpass.clone();
        // Detached on purpose: the passphrase prompt may outlive the
        // 3s activate timeout (PROTOCOL.md), so never block on it here.
        let ok = spawn_detached(
            &argv,
            &[
                ("SSH_ASKPASS", askpass.as_str()),
                ("SSH_ASKPASS_REQUIRE", "force"),
            ],
        );
        if !ok {
            eprintln!("neoscope-plugin-ssh: failed to spawn ssh-add");
        }
        return ok;
    }
    let Some(argv) = terminal_argv(&terminal_wrapper_argv(identities, &home)) else {
        eprintln!("neoscope-plugin-ssh: no askpass and no terminal for ssh-add fallback");
        return false;
    };
    spawn_detached(&argv, &[])
}

fn notify_ssh_add(alias: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Neoscope", "SSH", &format!("ssh-add: {alias}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn activate(payload: &Value, secondary: bool) -> bool {
    let alias = payload
        .get("alias")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if alias.is_empty() {
        return false;
    }
    if secondary {
        return neoscope_plugin_sdk::copy_to_clipboard(&format!("ssh {alias}"));
    }
    let identities: Vec<String> = payload
        .get("identities")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let ok = run_ssh_add(&identities);
    if ok {
        notify_ssh_add(alias);
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hosts_with_aliases_and_fields() {
        let config = r#"
Host web web-prod
  HostName 10.0.0.5
  User deploy
  Port 2222

Host *
  User nobody

Host db
  HostName db.internal
"#;
        let hosts = parse_ssh_config(config);
        assert_eq!(
            hosts,
            vec![
                SshHost {
                    alias: "web".into(),
                    hostname: "10.0.0.5".into(),
                    user: "deploy".into(),
                    port: "2222".into(),
                    identities: vec![],
                },
                SshHost {
                    alias: "web-prod".into(),
                    hostname: "10.0.0.5".into(),
                    user: "deploy".into(),
                    port: "2222".into(),
                    identities: vec![],
                },
                SshHost {
                    alias: "db".into(),
                    hostname: "db.internal".into(),
                    user: String::new(),
                    port: String::new(),
                    identities: vec![],
                },
            ]
        );
    }

    #[test]
    fn skips_pattern_and_negated_aliases() {
        let config = "Host prod-* *.example.com !blocked\n  HostName x\n";
        assert!(parse_ssh_config(config).is_empty());
    }

    #[test]
    fn target_string_formats_user_host_port() {
        let host = SshHost {
            alias: "web".into(),
            hostname: "10.0.0.5".into(),
            user: "deploy".into(),
            port: "2222".into(),
            identities: vec![],
        };
        assert_eq!(target_string(&host), "deploy@10.0.0.5:2222");
    }

    #[test]
    fn search_filters_by_alias_host_user() {
        let mut state = State {
            prefixes: vec!["/ssh".to_string()],
            options: json!({"limit": 8, "config": "/nonexistent-ssh-config"}),
            hosts: vec![
                SshHost {
                    alias: "web".into(),
                    hostname: "10.0.0.5".into(),
                    user: "deploy".into(),
                    port: String::new(),
                    identities: vec![],
                },
                SshHost {
                    alias: "db".into(),
                    hostname: "db.internal".into(),
                    user: String::new(),
                    port: String::new(),
                    identities: vec![],
                },
            ],
            ..Default::default()
        };
        // Avoid the TTL cache refresh clobbering our fixture.
        state.cache_at = Some(Instant::now());
        let items = search("/ssh deploy", &mut state);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], json!("web"));
        assert_eq!(
            items[0]["subtitle"],
            json!("deploy@10.0.0.5 · Enter: ssh-add · Alt+Enter: copy")
        );
    }

    #[test]
    fn parses_identity_files_per_host() {
        let config = "Host web\n  HostName 10.0.0.5\n  IdentityFile ~/.ssh/web\n  IdentityFile /keys/other\n\nHost db\n  HostName db.internal\n";
        let hosts = parse_ssh_config(config);
        assert_eq!(hosts.len(), 2);
        assert_eq!(
            hosts[0].identities,
            vec!["~/.ssh/web".to_string(), "/keys/other".to_string()]
        );
        assert!(hosts[1].identities.is_empty());
    }

    #[test]
    fn ssh_add_argv_expands_tilde_and_defaults_bare() {
        assert_eq!(ssh_add_argv(&[], "/home/u"), vec!["ssh-add"]);
        assert_eq!(
            ssh_add_argv(&["~/a".into(), "/b".into()], "/home/u"),
            vec!["ssh-add", "/home/u/a", "/b"]
        );
        assert_eq!(expand_identity_path("~", "/home/u"), "/home/u");
        assert_eq!(expand_identity_path("~root/x", "/home/u"), "~root/x");
    }

    #[test]
    fn terminal_wrapper_closes_on_success_stays_open_on_failure() {
        let argv = terminal_wrapper_argv(&["~/k".into()], "/home/u");
        assert_eq!(argv[0], "sh");
        assert_eq!(argv[1], "-c");
        assert!(argv[2].contains("'/home/u/k' && exit 0"));
        assert!(argv[2].contains("exec \"${SHELL:-/bin/sh}\""));
    }

    #[test]
    fn askpass_prefers_ksshaskpass_then_env_then_ssh_askpass() {
        let env = Some("/custom/askpass");
        let all = |n: &str| Some(format!("/bin/{n}"));
        assert_eq!(find_askpass(env, &all).as_deref(), Some("/bin/ksshaskpass"));
        let no_kde = |n: &str| (n == "ssh-askpass").then(|| "/bin/ssh-askpass".to_string());
        assert_eq!(
            find_askpass(env, &no_kde).as_deref(),
            Some("/custom/askpass")
        );
        assert_eq!(
            find_askpass(None, &no_kde).as_deref(),
            Some("/bin/ssh-askpass")
        );
        let none = |_: &str| None;
        assert_eq!(find_askpass(None, &none), None);
    }

    #[test]
    fn empty_alias_activation_fails() {
        assert!(!activate(&json!({"alias": ""}), false));
    }
}
