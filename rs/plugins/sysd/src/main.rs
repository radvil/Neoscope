use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, ActivateReply, Request, Response};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
struct UnitEntry {
    unit: String,
    load: String,
    active: String,
    sub: String,
    description: String,
}

impl UnitEntry {
    fn is_active(&self) -> bool {
        self.active == "active"
    }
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

fn list_units() -> Vec<UnitEntry> {
    let out = match Command::new("systemctl")
        .args([
            "--user",
            "list-units",
            "--type=service",
            "--all",
            "--plain",
            "--no-legend",
            "--no-pager",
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
    parse_units(&String::from_utf8_lossy(&out.stdout))
}

fn parse_units(text: &str) -> Vec<UnitEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 {
            continue;
        }
        let unit = tokens[0];
        if !unit.ends_with(".service") {
            continue;
        }
        let description = if tokens.len() > 4 {
            tokens[4..].join(" ")
        } else {
            String::new()
        };
        out.push(UnitEntry {
            unit: unit.to_string(),
            load: tokens[1].to_string(),
            active: tokens[2].to_string(),
            sub: tokens[3].to_string(),
            description,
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
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    let mut out = Vec::new();
    for unit in list_units() {
        if out.len() >= limit {
            break;
        }
        let hay = format!(
            "{} {}",
            unit.unit.to_lowercase(),
            unit.description.to_lowercase()
        );
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        out.push(row_for(&unit));
    }
    out
}

fn row_for(unit: &UnitEntry) -> Value {
    let state = format!("{}/{}", unit.active, unit.sub);
    let subtitle = if unit.description.is_empty() {
        format!("{state} · Enter: start/stop · Alt+Enter: restart")
    } else {
        format!(
            "{state} · {} · Enter: start/stop · Alt+Enter: restart",
            unit.description
        )
    };
    json!({
        "kind": "sysd",
        "plugin": "sysd",
        "provider": "sysd",
        "title": unit.unit,
        "subtitle": subtitle,
        "icon": "sysd.svg",
        "searchBarIcon": "sysd.svg",
        "uiSlot": "",
        "badge": if unit.is_active() { "active" } else { "" },
        "payload": {
            "unit": unit.unit,
            "active": unit.is_active(),
            "sub": unit.sub,
        }
    })
}

trait SystemctlRunner {
    fn run(&mut self, action: &str, unit: &str) -> bool;
}

struct RealRunner;

impl SystemctlRunner for RealRunner {
    fn run(&mut self, action: &str, unit: &str) -> bool {
        Command::new("systemctl")
            .args(["--user", action, unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn activate(payload: &Value, secondary: bool, runner: &mut impl SystemctlRunner) -> Value {
    let unit = payload
        .get("unit")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if unit.is_empty() {
        return json!({"ok": false, "error": "missing unit"});
    }
    let active = payload
        .get("active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let confirmed = payload
        .get("confirmed")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if confirmed {
        let action = payload
            .get("action")
            .and_then(Value::as_str)
            .filter(|a| matches!(*a, "start" | "stop" | "restart"))
            .unwrap_or("restart");
        let ok = runner.run(action, unit);
        return json!({"ok": ok});
    }

    let action = if secondary {
        "restart"
    } else if active {
        "stop"
    } else {
        "start"
    };
    ActivateReply::confirm(
        format!("Run systemctl --user {action} {unit}? Press Enter again to confirm"),
        json!({"unit": unit, "action": action, "confirmed": true}),
    )
    .into_value()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str =
        "NetworkManager.service              loaded active running Network Manager\n\
sshguard.service                    loaded failed failed  SSH Guard\n\
24 loaded units listed.\n";

    #[test]
    fn parses_units_and_skips_footer_lines() {
        let units = parse_units(SAMPLE);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].unit, "NetworkManager.service");
        assert_eq!(units[0].active, "active");
        assert_eq!(units[0].sub, "running");
        assert_eq!(units[0].description, "Network Manager");
        assert!(!units[1].is_active());
        assert_eq!(units[1].active, "failed");
    }

    #[test]
    fn row_badge_reflects_active_state() {
        let unit = UnitEntry {
            unit: "ssh.service".into(),
            load: "loaded".into(),
            active: "active".into(),
            sub: "running".into(),
            description: "OpenSSH".into(),
        };
        let row = row_for(&unit);
        assert_eq!(row["badge"], json!("active"));
        assert_eq!(row["title"], json!("ssh.service"));
        assert!(row["subtitle"]
            .as_str()
            .unwrap_or("")
            .contains("active/running"));

        let inactive = UnitEntry {
            active: "inactive".into(),
            ..unit
        };
        assert_eq!(row_for(&inactive)["badge"], json!(""));
    }

    #[derive(Default)]
    struct FakeRunner {
        calls: Vec<(String, String)>,
        ok: bool,
    }

    impl SystemctlRunner for FakeRunner {
        fn run(&mut self, action: &str, unit: &str) -> bool {
            self.calls.push((action.to_string(), unit.to_string()));
            self.ok
        }
    }

    #[test]
    fn activate_start_requires_confirmation() {
        let mut runner = FakeRunner {
            ok: true,
            ..Default::default()
        };
        let res = activate(
            &json!({"unit": "ssh.service", "active": false}),
            false,
            &mut runner,
        );
        assert_eq!(res["confirm"]["payload"]["action"], json!("start"));
        assert!(runner.calls.is_empty());

        let confirmed = activate(
            &json!({"unit": "ssh.service", "action": "start", "confirmed": true}),
            false,
            &mut runner,
        );
        assert_eq!(confirmed, json!({"ok": true}));
        assert_eq!(
            runner.calls,
            vec![("start".to_string(), "ssh.service".to_string())]
        );
    }

    #[test]
    fn activate_stop_and_restart_require_confirmation() {
        let mut runner = FakeRunner {
            ok: true,
            ..Default::default()
        };
        let stop = activate(
            &json!({"unit": "ssh.service", "active": true}),
            false,
            &mut runner,
        );
        assert_eq!(stop["confirm"]["payload"]["action"], json!("stop"));
        assert!(runner.calls.is_empty());

        let confirmed = activate(
            &json!({"unit": "ssh.service", "action": "stop", "confirmed": true}),
            false,
            &mut runner,
        );
        assert_eq!(confirmed, json!({"ok": true}));
        assert_eq!(
            runner.calls,
            vec![("stop".to_string(), "ssh.service".to_string())]
        );

        let restart = activate(
            &json!({"unit": "ssh.service", "active": true}),
            true,
            &mut runner,
        );
        assert_eq!(restart["confirm"]["payload"]["action"], json!("restart"));
    }

    #[test]
    fn activate_without_unit_fails() {
        let mut runner = FakeRunner::default();
        assert_eq!(
            activate(&json!({}), false, &mut runner),
            json!({"ok": false, "error": "missing unit"})
        );
    }
}
