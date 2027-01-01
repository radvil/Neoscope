use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
}

#[derive(Debug, Clone, PartialEq)]
struct ZoxideEntry {
    score: f64,
    path: String,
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
            let ok = activate_payload(&payload, secondary);
            Response::ok(req.id, json!({"ok": ok}))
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

fn search(query: &str, state: &State) -> Vec<Value> {
    let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref()) else {
        return vec![];
    };
    let limit = state
        .options
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(8)
        .max(1) as usize;
    let mut entries = zoxide_list(&rest);
    entries.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let sessions = tmux_sessions_map();
    let mut out = Vec::new();
    for entry in &entries {
        if out.len() >= limit {
            break;
        }
        if !Path::new(&entry.path).is_dir() {
            continue;
        }
        let Some(session) = session_name_for(&entry.path) else {
            continue;
        };
        let attached = sessions.get(&session).copied().unwrap_or(false);
        out.push(row_for(entry, &session, attached));
    }
    out
}

fn row_for(entry: &ZoxideEntry, session: &str, attached: bool) -> Value {
    let title = Path::new(&entry.path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&entry.path);
    let subtitle = format!("{} · Enter: tmux session · Alt+Enter: nvim", entry.path);
    json!({
        "kind": "zoxide",
        "plugin": "zoxide",
        "provider": "zoxide",
        "title": title,
        "subtitle": subtitle,
        "icon": "zoxide.svg",
        "searchBarIcon": "zoxide.svg",
        "uiSlot": "",
        "badge": if attached { "attached" } else { "" },
        "payload": {
            "path": entry.path,
            "session": session,
        }
    })
}

/// Session name derived exactly like zmux's `__get_session_name`:
/// directory basename, one leading `"."` stripped, uppercased, `"."` -> `"-"`.
fn session_name_for(path: &str) -> Option<String> {
    let base = Path::new(path).file_name()?.to_string_lossy();
    let base = base.strip_prefix('.').unwrap_or(&base);
    if base.is_empty() {
        return None;
    }
    Some(base.to_ascii_uppercase().replace('.', "-"))
}

fn zoxide_list(keywords: &str) -> Vec<ZoxideEntry> {
    let Some(bin) = which("zoxide") else {
        return vec![];
    };
    let mut cmd = Command::new(bin);
    cmd.args(["query", "--list", "--score"]);
    let words: Vec<&str> = keywords.split_whitespace().collect();
    if !words.is_empty() {
        cmd.arg("--");
        cmd.args(&words);
    }
    let out = match cmd.stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(out) => out,
        Err(_) => return vec![],
    };
    if !out.status.success() {
        return vec![];
    }
    parse_zoxide_list(&String::from_utf8_lossy(&out.stdout))
}

fn parse_zoxide_list(text: &str) -> Vec<ZoxideEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        // zoxide pads scores for alignment, so lines may start with spaces.
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(idx) = line.find(char::is_whitespace) else {
            continue;
        };
        let (score_str, rest) = line.split_at(idx);
        let Ok(score) = score_str.parse::<f64>() else {
            continue;
        };
        let path = rest.trim_start();
        if path.is_empty() {
            continue;
        }
        out.push(ZoxideEntry {
            score,
            path: path.to_string(),
        });
    }
    out
}

fn tmux_sessions_map() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    let Some(out) = run_tmux(&[
        "list-sessions",
        "-F",
        "#{session_name}\t#{session_attached}",
    ]) else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut it = line.splitn(2, '\t');
        let name = it.next().unwrap_or("").trim();
        let attached = it
            .next()
            .map(|v| !v.trim().is_empty() && v.trim() != "0")
            .unwrap_or(false);
        if !name.is_empty() {
            map.insert(name.to_string(), attached);
        }
    }
    map
}

fn tmux_bin() -> Option<String> {
    which("tmux")
}

fn run_tmux(args: &[&str]) -> Option<std::process::Output> {
    let bin = tmux_bin()?;
    Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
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
    // minimal split (no shell exec). Handles quotes/spaces.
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

fn terminal_argv(tmux_args: &[String]) -> Option<Vec<String>> {
    if let Some(kitty) = which("kitty") {
        let mut argv = vec![kitty, "tmux".to_string()];
        argv.extend(tmux_args.iter().cloned());
        return Some(argv);
    }
    if let Ok(terminal) = std::env::var("TERMINAL") {
        let base = shell_split_like(&terminal);
        if !base.is_empty() {
            let mut argv = base;
            argv.push("-e".to_string());
            argv.push("tmux".to_string());
            argv.extend(tmux_args.iter().cloned());
            return Some(argv);
        }
    }
    if let Some(xdg) = which("xdg-terminal-exec") {
        let mut argv = vec![xdg, "tmux".to_string()];
        argv.extend(tmux_args.iter().cloned());
        return Some(argv);
    }
    None
}

fn pick_most_recent_client(text: &str) -> Option<String> {
    let mut best: Option<(f64, String)> = None;
    for line in text.lines() {
        let mut it = line.splitn(2, '\t');
        let tty = it.next().unwrap_or("").trim();
        let activity: f64 = it.next().unwrap_or("0").trim().parse().unwrap_or(0.0);
        if tty.is_empty() {
            continue;
        }
        match &best {
            Some((best_activity, _)) if *best_activity >= activity => {}
            _ => best = Some((activity, tty.to_string())),
        }
    }
    best.map(|(_, tty)| tty)
}

trait TmuxOps {
    fn most_recent_client(&mut self) -> Option<String>;
    fn has_session(&mut self, name: &str) -> bool;
    fn new_detached(&mut self, name: &str, path: &str, nvim: bool) -> bool;
    fn switch_client(&mut self, tty: &str, name: &str) -> bool;
    fn kill_session(&mut self, name: &str);
    fn spawn_terminal(&mut self, tmux_args: &[String]) -> bool;
}

struct RealOps;

impl TmuxOps for RealOps {
    fn most_recent_client(&mut self) -> Option<String> {
        let out = run_tmux(&["list-clients", "-F", "#{client_name}\t#{client_activity}"])?;
        if !out.status.success() {
            return None;
        }
        pick_most_recent_client(&String::from_utf8_lossy(&out.stdout))
    }

    fn has_session(&mut self, name: &str) -> bool {
        run_tmux(&["has-session", "-t", name]).is_some_and(|o| o.status.success())
    }

    fn new_detached(&mut self, name: &str, path: &str, nvim: bool) -> bool {
        let mut args = vec!["new-session", "-s", name, "-d", "-c", path];
        if nvim {
            args.push("nvim");
        }
        run_tmux(&args).is_some_and(|o| o.status.success())
    }

    fn switch_client(&mut self, tty: &str, name: &str) -> bool {
        run_tmux(&["switch-client", "-c", tty, "-t", name]).is_some_and(|o| o.status.success())
    }

    fn kill_session(&mut self, name: &str) {
        let _ = run_tmux(&["kill-session", "-t", name]);
    }

    fn spawn_terminal(&mut self, tmux_args: &[String]) -> bool {
        let Some(argv) = terminal_argv(tmux_args) else {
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
}

/// zmux-compatible handoff: switch an attached tmux client to the directory's
/// session, creating it at `path` when missing; otherwise attach via a
/// spawned terminal. `secondary` (Alt+Enter) starts new sessions with nvim.
fn activate_with(path: &str, name: &str, secondary: bool, ops: &mut impl TmuxOps) -> bool {
    if name.is_empty() || !Path::new(path).is_dir() {
        return false;
    }
    let client = ops.most_recent_client();
    if ops.has_session(name) {
        if let Some(tty) = client.as_deref() {
            if ops.switch_client(tty, name) {
                return true;
            }
        }
        let args = vec!["attach".to_string(), "-t".to_string(), name.to_string()];
        return ops.spawn_terminal(&args);
    }
    if let Some(tty) = client.as_deref() {
        if ops.new_detached(name, path, secondary) {
            if ops.switch_client(tty, name) {
                return true;
            }
            ops.kill_session(name);
        }
    }
    let mut args = vec![
        "new-session".to_string(),
        "-s".to_string(),
        name.to_string(),
        "-c".to_string(),
        path.to_string(),
    ];
    if secondary {
        args.push("nvim".to_string());
    }
    ops.spawn_terminal(&args)
}

fn activate_payload(payload: &Value, secondary: bool) -> bool {
    let path = payload
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if path.is_empty() {
        return false;
    }
    let name = payload
        .get("session")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| session_name_for(&path).unwrap_or_default());
    if name.is_empty() || tmux_bin().is_none() {
        return false;
    }
    let mut ops = RealOps;
    activate_with(&path, &name, secondary, &mut ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_names_match_zmux_rules() {
        assert_eq!(
            session_name_for("/home/me/project").as_deref(),
            Some("PROJECT")
        );
        assert_eq!(
            session_name_for("/home/me/.config").as_deref(),
            Some("CONFIG")
        );
        assert_eq!(
            session_name_for("/home/me/my.project/").as_deref(),
            Some("MY-PROJECT")
        );
        assert_eq!(
            session_name_for("/home/me/.hidden.dir").as_deref(),
            Some("HIDDEN-DIR")
        );
        assert_eq!(session_name_for("/"), None);
    }

    #[test]
    fn parses_zoxide_list_with_scores_and_spaces() {
        let text = "42.5 /home/me/alpha\n 3.0 /home/me/proj with spaces\n  0.5 /tmp\nbad line\n7\n";
        let entries = parse_zoxide_list(text);
        assert_eq!(
            entries,
            vec![
                ZoxideEntry {
                    score: 42.5,
                    path: "/home/me/alpha".to_string()
                },
                ZoxideEntry {
                    score: 3.0,
                    path: "/home/me/proj with spaces".to_string()
                },
                ZoxideEntry {
                    score: 0.5,
                    path: "/tmp".to_string()
                }
            ]
        );
    }

    #[test]
    fn picks_most_recent_client() {
        let text = "/dev/pts/1\t100\t20\n/dev/pts/2\t300\t10\n";
        assert_eq!(pick_most_recent_client(text).as_deref(), Some("/dev/pts/1"));
        assert_eq!(pick_most_recent_client(""), None);
    }

    #[test]
    fn row_has_badge_and_payload() {
        let entry = ZoxideEntry {
            score: 1.0,
            path: "/home/me/project".to_string(),
        };
        let row = row_for(&entry, "PROJECT", true);
        assert_eq!(row["title"], json!("project"));
        assert_eq!(row["badge"], json!("attached"));
        assert_eq!(row["payload"]["path"], json!("/home/me/project"));
        assert_eq!(row["payload"]["session"], json!("PROJECT"));
        let row = row_for(&entry, "PROJECT", false);
        assert_eq!(row["badge"], json!(""));
    }

    #[derive(Default)]
    struct FakeOps {
        client: Option<String>,
        has: bool,
        new_ok: bool,
        switch_ok: bool,
        spawn_ok: bool,
        calls: Vec<String>,
    }

    impl TmuxOps for FakeOps {
        fn most_recent_client(&mut self) -> Option<String> {
            self.calls.push("most_recent_client".to_string());
            self.client.clone()
        }
        fn has_session(&mut self, name: &str) -> bool {
            self.calls.push(format!("has_session:{name}"));
            self.has
        }
        fn new_detached(&mut self, name: &str, path: &str, nvim: bool) -> bool {
            self.calls
                .push(format!("new_detached:{name}:{path}:{nvim}"));
            self.new_ok
        }
        fn switch_client(&mut self, tty: &str, name: &str) -> bool {
            self.calls.push(format!("switch_client:{tty}:{name}"));
            self.switch_ok
        }
        fn kill_session(&mut self, name: &str) {
            self.calls.push(format!("kill_session:{name}"));
        }
        fn spawn_terminal(&mut self, tmux_args: &[String]) -> bool {
            self.calls
                .push(format!("spawn_terminal:{}", tmux_args.join(" ")));
            self.spawn_ok
        }
    }

    fn dir() -> String {
        std::env::temp_dir().to_string_lossy().to_string()
    }

    #[test]
    fn existing_session_with_client_switches() {
        let mut ops = FakeOps {
            client: Some("/dev/pts/1".to_string()),
            has: true,
            switch_ok: true,
            ..Default::default()
        };
        assert!(activate_with(&dir(), "NAME", false, &mut ops));
        assert!(ops
            .calls
            .contains(&"switch_client:/dev/pts/1:NAME".to_string()));
        assert!(!ops.calls.iter().any(|c| c.starts_with("spawn_terminal")));
    }

    #[test]
    fn existing_session_without_client_opens_terminal_attach() {
        let mut ops = FakeOps {
            has: true,
            spawn_ok: true,
            ..Default::default()
        };
        assert!(activate_with(&dir(), "NAME", false, &mut ops));
        assert!(ops
            .calls
            .contains(&"spawn_terminal:attach -t NAME".to_string()));
    }

    #[test]
    fn missing_session_with_client_creates_detached_and_switches() {
        let mut ops = FakeOps {
            client: Some("/dev/pts/1".to_string()),
            has: false,
            new_ok: true,
            switch_ok: true,
            ..Default::default()
        };
        let path = dir();
        assert!(activate_with(&path, "NAME", false, &mut ops));
        assert!(ops
            .calls
            .contains(&format!("new_detached:NAME:{path}:false")));
        assert!(ops
            .calls
            .contains(&"switch_client:/dev/pts/1:NAME".to_string()));
        assert!(!ops.calls.iter().any(|c| c.starts_with("spawn_terminal")));
    }

    #[test]
    fn missing_session_with_client_switch_failure_cleans_up_and_opens_terminal() {
        let mut ops = FakeOps {
            client: Some("/dev/pts/1".to_string()),
            has: false,
            new_ok: true,
            switch_ok: false,
            spawn_ok: true,
            ..Default::default()
        };
        let path = dir();
        assert!(activate_with(&path, "NAME", true, &mut ops));
        assert!(ops.calls.contains(&"kill_session:NAME".to_string()));
        let expected = format!("spawn_terminal:new-session -s NAME -c {path} nvim");
        assert!(ops.calls.contains(&expected), "{:?}", ops.calls);
    }

    #[test]
    fn missing_session_without_client_opens_terminal() {
        let mut ops = FakeOps {
            spawn_ok: true,
            ..Default::default()
        };
        let path = dir();
        assert!(activate_with(&path, "NAME", false, &mut ops));
        let expected = format!("spawn_terminal:new-session -s NAME -c {path}");
        assert!(ops.calls.contains(&expected), "{:?}", ops.calls);
    }

    #[test]
    fn invalid_directory_does_nothing() {
        let mut ops = FakeOps::default();
        assert!(!activate_with(
            "/definitely/not/a/real/directory",
            "NAME",
            false,
            &mut ops
        ));
        assert!(ops.calls.is_empty());
    }
}
