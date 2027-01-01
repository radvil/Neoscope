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
        out.push(row_for(host));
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

fn row_for(host: &SshHost) -> Value {
    json!({
        "kind": "ssh",
        "plugin": "ssh",
        "provider": "ssh",
        "title": host.alias,
        "subtitle": format!("{} · Enter: ssh · Alt+Enter: copy", target_string(host)),
        "icon": "ssh.svg",
        "searchBarIcon": "ssh.svg",
        "uiSlot": "",
        "payload": {
            "alias": host.alias,
            "hostname": host.hostname,
            "user": host.user,
            "port": host.port,
        }
    })
}

fn is_pattern(alias: &str) -> bool {
    alias.contains('*') || alias.contains('?') || alias.starts_with('!')
}

fn parse_ssh_config(text: &str) -> Vec<SshHost> {
    let mut hosts: Vec<SshHost> = Vec::new();
    let mut aliases: Vec<String> = Vec::new();
    let mut hostname = String::new();
    let mut user = String::new();
    let mut port = String::new();

    let flush = |aliases: &mut Vec<String>,
                 hostname: &mut String,
                 user: &mut String,
                 port: &mut String,
                 hosts: &mut Vec<SshHost>| {
        if !aliases.is_empty() {
            let host = if hostname.is_empty() {
                aliases[0].clone()
            } else {
                hostname.clone()
            };
            for alias in aliases.iter() {
                hosts.push(SshHost {
                    alias: alias.clone(),
                    hostname: host.clone(),
                    user: user.clone(),
                    port: port.clone(),
                });
            }
        }
        aliases.clear();
        hostname.clear();
        user.clear();
        port.clear();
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
            _ => {}
        }
    }
    flush(
        &mut aliases,
        &mut hostname,
        &mut user,
        &mut port,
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

fn activate(payload: &Value, secondary: bool) -> bool {
    let alias = payload
        .get("alias")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if alias.is_empty() {
        return false;
    }
    let command = vec!["ssh".to_string(), alias.to_string()];
    if secondary {
        return neoscope_plugin_sdk::copy_to_clipboard(&command.join(" "));
    }
    let Some(argv) = terminal_argv(&command) else {
        return false;
    };
    let Some((prog, rest)) = argv.split_first() else {
        return false;
    };
    Command::new(prog)
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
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
                },
                SshHost {
                    alias: "web-prod".into(),
                    hostname: "10.0.0.5".into(),
                    user: "deploy".into(),
                    port: "2222".into(),
                },
                SshHost {
                    alias: "db".into(),
                    hostname: "db.internal".into(),
                    user: String::new(),
                    port: String::new(),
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
                },
                SshHost {
                    alias: "db".into(),
                    hostname: "db.internal".into(),
                    user: String::new(),
                    port: String::new(),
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
            json!("deploy@10.0.0.5 · Enter: ssh · Alt+Enter: copy")
        );
    }

    #[test]
    fn empty_alias_activation_fails() {
        assert!(!activate(&json!({"alias": ""}), false));
    }
}
