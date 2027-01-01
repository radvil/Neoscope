use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, ActivateReply, Request, Response};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
struct ProcEntry {
    pid: u32,
    pcpu: f64,
    pmem: f64,
    rss_kb: u64,
    comm: String,
    args: String,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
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
            let mut runner = RealRunner;
            Response::ok(req.id, activate(&payload, secondary, &mut runner))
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

fn sort_field(options: &Value) -> &'static str {
    match options.get("sort").and_then(Value::as_str) {
        Some("mem") | Some("memory") => "pmem",
        _ => "pcpu",
    }
}

fn list_processes(sort: &str) -> Vec<ProcEntry> {
    let sort_arg = format!("--sort=-{sort}");
    let out = match Command::new("ps")
        .args([
            "-eo",
            "pid=,pcpu=,pmem=,rss=,comm=,args=",
            &sort_arg,
            "--no-headers",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) => out,
        Err(_) => return vec![],
    };
    if !out.status.success() {
        return vec![];
    }
    parse_ps_output(&String::from_utf8_lossy(&out.stdout), sort)
}

fn parse_ps_output(text: &str, sort: &str) -> Vec<ProcEntry> {
    let mut out = Vec::new();
    let own_pid = std::process::id();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 5 {
            continue;
        }
        let Ok(pid) = tokens[0].parse::<u32>() else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        let pcpu = tokens[1].parse::<f64>().unwrap_or(0.0);
        let pmem = tokens[2].parse::<f64>().unwrap_or(0.0);
        let rss_kb = tokens[3].parse::<u64>().unwrap_or(0);
        let comm = tokens[4].to_string();
        let args = if tokens.len() > 5 {
            tokens[5..].join(" ")
        } else {
            comm.clone()
        };
        out.push(ProcEntry {
            pid,
            pcpu,
            pmem,
            rss_kb,
            comm,
            args,
        });
    }
    if sort == "pmem" {
        out.sort_by(|a, b| {
            b.pmem
                .partial_cmp(&a.pmem)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    } else {
        out.sort_by(|a, b| {
            b.pcpu
                .partial_cmp(&a.pcpu)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    out
}

fn search(query: &str, state: &State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
        return vec![];
    };
    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .max(1) as usize;
    let sort = sort_field(&state.options);
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    filter_entries(list_processes(sort), &terms, limit)
}

fn filter_entries(entries: Vec<ProcEntry>, terms: &[String], limit: usize) -> Vec<Value> {
    let mut out = Vec::new();
    for entry in entries {
        if out.len() >= limit {
            break;
        }
        let hay = format!(
            "{} {}",
            entry.comm.to_lowercase(),
            entry.args.to_lowercase()
        );
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        out.push(row_for(&entry));
    }
    out
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn row_for(entry: &ProcEntry) -> Value {
    let rss_mb = entry.rss_kb as f64 / 1024.0;
    json!({
        "kind": "ps",
        "plugin": "ps",
        "provider": "ps",
        "title": entry.comm,
        "subtitle": format!(
            "PID {} · {:.1}% CPU · {:.1}% mem · {:.0}MB · {}",
            entry.pid,
            entry.pcpu,
            entry.pmem,
            rss_mb,
            truncate_chars(&entry.args, 80)
        ),
        "icon": "ps.svg",
        "searchBarIcon": "ps.svg",
        "uiSlot": "",
        "payload": {
            "pid": entry.pid,
            "comm": entry.comm,
            "args": entry.args,
        }
    })
}

trait KillRunner {
    fn kill(&mut self, pid: u32, signal: &str) -> bool;
}

struct RealRunner;

impl KillRunner for RealRunner {
    fn kill(&mut self, pid: u32, signal: &str) -> bool {
        Command::new("kill")
            .args([format!("-{signal}"), pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn activate(payload: &Value, secondary: bool, runner: &mut impl KillRunner) -> Value {
    let Some(pid) = payload.get("pid").and_then(Value::as_u64) else {
        return json!({"ok": false, "error": "missing pid"});
    };
    let pid = pid as u32;
    let comm = payload.get("comm").and_then(Value::as_str).unwrap_or("");
    let confirmed = payload
        .get("confirmed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let signal = if secondary {
        "KILL"
    } else {
        payload
            .get("signal")
            .and_then(Value::as_str)
            .filter(|s| *s == "TERM" || *s == "KILL")
            .unwrap_or("TERM")
    };
    if !confirmed {
        let label = if comm.is_empty() {
            format!("PID {pid}")
        } else {
            format!("PID {pid} ({comm})")
        };
        return ActivateReply::confirm(
            format!("Kill {label} with SIG{signal}? Press Enter again to confirm"),
            json!({"pid": pid, "comm": comm, "signal": signal, "confirmed": true}),
        )
        .into_value();
    }
    let ok = runner.kill(pid, signal);
    json!({"ok": ok})
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str =
        "  1234  12.5  1.5  20480  firefox  /usr/lib/firefox/firefox --new-window\n\
  99   0.0   0.1   1024  systemd  /sbin/init splash\n\
  200  3.0   4.0  8192  comm-with-dash  /usr/bin/prog --flag value\n";

    #[test]
    fn parses_ps_output_and_sorts() {
        let entries = parse_ps_output(SAMPLE, "pcpu");
        let pids: Vec<u32> = entries.iter().map(|e| e.pid).collect();
        assert_eq!(pids, vec![1234, 200, 99]);
        assert_eq!(entries[0].comm, "firefox");
        assert_eq!(entries[0].args, "/usr/lib/firefox/firefox --new-window");
        assert_eq!(entries[0].rss_kb, 20480);

        let by_mem = parse_ps_output(SAMPLE, "pmem");
        assert_eq!(by_mem[0].pid, 200);
    }

    #[test]
    fn search_filters_and_limits() {
        let entries = parse_ps_output(SAMPLE, "pcpu");
        let items = filter_entries(entries.clone(), &["--flag".to_string()], 2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], json!("comm-with-dash"));
        assert_eq!(items[0]["payload"]["pid"], json!(200));

        let limited = filter_entries(entries, &[], 2);
        assert_eq!(limited.len(), 2);
    }

    #[derive(Default)]
    struct FakeRunner {
        calls: Vec<(u32, String)>,
        ok: bool,
    }

    impl KillRunner for FakeRunner {
        fn kill(&mut self, pid: u32, signal: &str) -> bool {
            self.calls.push((pid, signal.to_string()));
            self.ok
        }
    }

    #[test]
    fn activate_requires_confirmation_and_selects_signal() {
        let mut runner = FakeRunner {
            ok: true,
            ..Default::default()
        };
        let first = activate(&json!({"pid": 1234, "comm": "firefox"}), false, &mut runner);
        let confirm = first.get("confirm").expect("expected confirm prompt");
        assert_eq!(
            confirm["payload"],
            json!({"pid": 1234, "comm": "firefox", "signal": "TERM", "confirmed": true})
        );
        assert!(runner.calls.is_empty());

        let second = activate(
            &json!({"pid": 1234, "comm": "firefox", "signal": "TERM", "confirmed": true}),
            false,
            &mut runner,
        );
        assert_eq!(second, json!({"ok": true}));
        assert_eq!(runner.calls, vec![(1234, "TERM".to_string())]);

        // Alt+Enter selects SIGKILL.
        let kill = activate(&json!({"pid": 99, "confirmed": true}), true, &mut runner);
        assert_eq!(kill, json!({"ok": true}));
        assert_eq!(runner.calls[1], (99, "KILL".to_string()));
    }

    #[test]
    fn activate_without_pid_fails() {
        let mut runner = FakeRunner::default();
        assert_eq!(
            activate(&json!({}), false, &mut runner),
            json!({"ok": false, "error": "missing pid"})
        );
    }
}
