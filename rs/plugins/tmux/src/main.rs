use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Default)]
struct Session {
    name: String,
    windows: String,
    attached: bool,
    activity: String,
    activity_epoch: f64,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    cache_at: Option<Instant>,
    cache: Vec<Session>,
    // Plugin-local MRU (session names activated via this plugin). Not global
    // tmux focus history; resets when plugin process restarts.
    mru: Vec<String>,
    last_activated: Option<String>,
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
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let auto_focus = state
                .options
                .get("autoFocusOnSelect")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let ok = activate(&payload, secondary, auto_focus);
            if ok && !name.is_empty() {
                let mru_enabled = state
                    .options
                    .get("mru")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if mru_enabled {
                    if let Some(prev) = state.last_activated.clone() {
                        if prev != name {
                            touch_mru(&mut state.mru, &prev);
                        }
                    }
                    state.mru.retain(|x| x != &name);
                    state.last_activated = Some(name);
                }
            }
            state.cache_at = None;
            Response::ok(req.id, json!({"ok": ok}))
        }
        "action" => {
            let action = req
                .params
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            if action != "delete" {
                return Response::ok(req.id, json!({"handled": false}));
            }
            let ok = delete_session(&payload);
            state.cache_at = None;
            Response::ok(req.id, json!({"handled": ok}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn touch_mru(mru: &mut Vec<String>, id: &str) {
    if id.is_empty() {
        return;
    }
    mru.retain(|x| x != id);
    mru.insert(0, id.to_string());
    if mru.len() > 64 {
        mru.truncate(64);
    }
}

fn sort_by_mru(sessions: &mut [Session], mru: &[String], last_activated: Option<&str>) {
    use std::collections::HashMap;
    let rank: HashMap<&str, usize> = mru
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    // Stable sort: most-recently-blurred MRU sessions first, then unknowns in
    // original (activity) order, then currently-active session last.
    sessions.sort_by_key(|s| {
        let id = s.name.as_str();
        if Some(id) == last_activated {
            return usize::MAX;
        }
        rank.get(id).copied().unwrap_or(usize::MAX / 2)
    });
}

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.to_string());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes)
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
    let terms: Vec<String> = rest
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    refresh_cache(state);
    let mut sessions: Vec<Session> = state.cache.clone();
    let mru_enabled = state
        .options
        .get("mru")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if mru_enabled {
        sort_by_mru(&mut sessions, &state.mru, state.last_activated.as_deref());
    }
    let mut out = Vec::new();
    for s in &sessions {
        let hay = s.name.to_lowercase();
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let mut parts = Vec::new();
        if !s.windows.is_empty() {
            parts.push(format!("{} windows", s.windows));
        }
        if s.attached {
            parts.push("attached".to_string());
        }
        if !s.activity.is_empty() {
            parts.push(s.activity.clone());
        }
        let flags = parts.join(" · ");
        out.push(json!({
            "kind": "tmux",
            "plugin": "tmux",
            "provider": "tmux",
            "title": s.name,
            "subtitle": format!("{flags} · Enter: switch/attach · Alt+Enter: new terminal · Ctrl+D: kill"),
            "icon": "tmux.svg",
            "searchBarIcon": "tmux.svg",
            "uiSlot": "",
            "badge": if s.attached { "attached" } else { "" },
            "payload": {
                "name": s.name,
                "windows": s.windows,
                "attached": s.attached,
                "activity": s.activity
            },
            "actions": [{"name":"delete","label":"Kill session"}]
        }));
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn refresh_cache(state: &mut State) {
    if let Some(at) = state.cache_at {
        if at.elapsed() < Duration::from_millis(500) {
            return;
        }
    }
    let mut sessions = list_sessions();
    // Most recent activity first.
    sessions.sort_by(|a, b| {
        b.activity_epoch
            .partial_cmp(&a.activity_epoch)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    state.cache = sessions;
    state.cache_at = Some(Instant::now());
}

fn tmux_bin() -> Option<String> {
    // simple PATH lookup
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let c = dir.join("tmux");
        if c.is_file() {
            return Some(c.to_string_lossy().to_string());
        }
    }
    None
}

fn run_tmux(args: &[&str]) -> Option<std::process::Output> {
    let bin = tmux_bin()?;
    Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
}

fn list_sessions() -> Vec<Session> {
    let Some(out) = run_tmux(&[
        "list-sessions",
        "-F",
        "#{session_name}\t#{session_windows}\t#{session_attached}\t#{session_activity}",
    ]) else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let mut sessions = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0].to_string();
        let windows = parts[1].to_string();
        let attached = !parts[2].is_empty() && parts[2] != "0";
        let activity_epoch: f64 = parts[3].parse().unwrap_or(0.0);
        let activity = if activity_epoch > 0.0 {
            format!("last active {}", age(now - activity_epoch))
        } else {
            String::new()
        };
        sessions.push(Session {
            name,
            windows,
            attached,
            activity,
            activity_epoch,
        });
    }
    sessions
}

fn age(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s < 60 {
        return format!("{s}s ago");
    }
    if s < 3600 {
        return format!("{}m ago", s / 60);
    }
    if s < 86400 {
        return format!("{}h ago", s / 3600);
    }
    format!("{}d ago", s / 86400)
}

fn switch_most_recent_client(name: &str) -> bool {
    let Some(out) = run_tmux(&["list-clients", "-F", "#{client_name}\t#{client_activity}"]) else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut best: Option<(f64, String)> = None;
    for line in text.lines() {
        let mut it = line.splitn(2, '\t');
        let tty = it.next().unwrap_or("").trim();
        let activity = it.next().unwrap_or("0").trim();
        if tty.is_empty() {
            continue;
        }
        let a: f64 = activity.parse().unwrap_or(0.0);
        match &best {
            Some((ba, _)) if *ba >= a => {}
            _ => best = Some((a, tty.to_string())),
        }
    }
    let Some((_, tty)) = best else {
        return false;
    };
    let Some(out2) = run_tmux(&["switch-client", "-c", &tty, "-t", name]) else {
        return false;
    };
    out2.status.success()
}

fn terminal_attach_argv(name: &str) -> Option<Vec<String>> {
    if let Some(kitty) = which("kitty") {
        return Some(vec![
            kitty,
            "tmux".to_string(),
            "attach".to_string(),
            "-t".to_string(),
            name.to_string(),
        ]);
    }
    if let Ok(terminal) = std::env::var("TERMINAL") {
        let base = shell_split_like(&terminal);
        if !base.is_empty() {
            let mut argv = base;
            argv.extend([
                "-e".to_string(),
                "tmux".to_string(),
                "attach".to_string(),
                "-t".to_string(),
                name.to_string(),
            ]);
            return Some(argv);
        }
    }
    if let Some(xdg) = which("xdg-terminal-exec") {
        return Some(vec![
            xdg,
            "tmux".to_string(),
            "attach".to_string(),
            "-t".to_string(),
            name.to_string(),
        ]);
    }
    None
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

fn session_has_client(name: &str) -> bool {
    let Some(out) = run_tmux(&["list-clients", "-F", "#{client_session}"]) else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().any(|l| l.trim() == name)
}

const KNOWN_TERMINALS: &[&str] = &[
    "alacritty",
    "kitty",
    "konsole",
    "foot",
    "wezterm",
    "ghostty",
    "gnome-terminal",
    "xfce4-terminal",
    "tilix",
    "terminator",
    "xterm",
    "urxvt",
    "st",
    "rio",
    "warp",
];

fn parse_proc_stat_comm_and_ppid(stat: &str) -> Option<(String, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = stat[open + 1..close].trim().to_lowercase();
    let rest = stat.get(close + 1..)?.trim();
    // Fields after `)`: state (0), ppid (1), ...
    let ppid = rest.split_whitespace().nth(1)?.parse::<u32>().ok()?;
    Some((comm, ppid))
}

fn ancestor_terminal_hints(client_pid: u32) -> Vec<String> {
    let mut hints = Vec::new();
    let mut pid = client_pid;
    for _ in 0..8 {
        if pid <= 1 {
            break;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            break;
        };
        let Some((comm, ppid)) = parse_proc_stat_comm_and_ppid(&stat) else {
            break;
        };
        let is_shell_or_tmux = matches!(
            comm.as_str(),
            "tmux" | "tmux: client" | "bash" | "fish" | "zsh" | "sh" | "dash" | "nu" | "login"
        );
        if !comm.is_empty() && !is_shell_or_tmux {
            // Normalize e.g. `wezterm-gui` -> also match `wezterm`
            if let Some(prefix) = comm.strip_suffix("-gui") {
                if !hints.iter().any(|h| h == prefix) {
                    hints.push(prefix.to_string());
                }
            }
            if !hints.iter().any(|h| h == &comm) {
                hints.push(comm);
            }
        }
        if ppid == pid {
            break;
        }
        pid = ppid;
    }
    hints
}

fn attached_client_terminal_hints(name: &str) -> Vec<String> {
    let Some(out) = run_tmux(&[
        "list-clients",
        "-F",
        "#{client_session}\t#{client_pid}\t#{client_activity}",
    ]) else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut best: Option<(f64, u32)> = None;
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let session = parts.next().unwrap_or("").trim();
        let pid = parts.next().unwrap_or("").trim().parse::<u32>().ok();
        let activity = parts
            .next()
            .unwrap_or("0")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0);
        if session != name {
            continue;
        }
        let Some(pid) = pid else {
            continue;
        };
        match best {
            Some((ba, _)) if ba >= activity => {}
            _ => best = Some((activity, pid)),
        }
    }
    match best {
        Some((_, pid)) => ancestor_terminal_hints(pid),
        None => vec![],
    }
}

fn score_window_candidate(entry: &Value, needle: &str, client_terminals: &[String]) -> Option<u8> {
    let arr = entry.as_array()?;
    let id = arr.first().and_then(Value::as_str).unwrap_or("").trim();
    let text = arr.get(1).and_then(Value::as_str).unwrap_or("").trim();
    if id.is_empty() || text.is_empty() {
        return None;
    }
    let icon_l = arr
        .get(2)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let subtext_l = arr
        .get(5)
        .and_then(Value::as_object)
        .and_then(|p| p.get("subtext"))
        .and_then(Value::as_object)
        .and_then(|o| o.get("data"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    if subtext_l.starts_with("switch to desktop") || id.starts_with("8_") {
        return None;
    }
    let text_l = text.to_lowercase();
    // Avoid focusing the Neoscope launcher window itself.
    if text_l.contains("neoscope-gui") {
        return None;
    }
    if !text_l.contains(needle) {
        return None;
    }

    let id_l = id.to_lowercase();
    let has_terminal_hint = |hint: &str| {
        !hint.is_empty()
            && (icon_l.contains(hint) || subtext_l.contains(hint) || id_l.contains(hint))
    };
    let matches_client = client_terminals.iter().any(|h| has_terminal_hint(h));
    let matches_known = KNOWN_TERMINALS.iter().any(|h| has_terminal_hint(h));
    let is_marked_tmux = text_l.contains("[tmux]");

    if is_marked_tmux && (matches_client || matches_known) {
        Some(4)
    } else if is_marked_tmux {
        Some(3)
    } else if matches_client {
        Some(2)
    } else if matches_known {
        Some(1)
    } else {
        // Never focus non-terminal windows (e.g., browsers with matching tab titles).
        None
    }
}

fn select_best_window_id<'a>(
    entries: &'a [Value],
    name: &str,
    client_terminals: &[String],
) -> Option<&'a str> {
    let needle = name.to_lowercase();
    let mut best: Option<(u8, &'a str)> = None;
    for entry in entries {
        let Some(score) = score_window_candidate(entry, &needle, client_terminals) else {
            continue;
        };
        let Some(id) = entry
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
        else {
            continue;
        };
        let id = id.trim();
        match best {
            Some((best_score, _)) if best_score >= score => {}
            _ => best = Some((score, id)),
        }
    }
    best.map(|(_, id)| id)
}

fn focus_window_for_session(name: &str) -> bool {
    // Best-effort (KDE/KWin): focus a terminal window whose title contains the
    // tmux session name, preferring `[tmux]` markers and the attached client's
    // terminal over unrelated windows (such as browser tabs).
    if name.trim().is_empty() {
        return false;
    }
    let out = match Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "call",
            "org.kde.KWin",
            "/WindowsRunner",
            "org.kde.krunner1",
            "Match",
            "s",
            name,
        ])
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) => o,
        Err(_) => return false,
    };
    if !out.status.success() {
        return false;
    }
    let payload: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let entries = payload
        .get("data")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let client_terminals = attached_client_terminal_hints(name);
    let Some(id) = select_best_window_id(&entries, name, &client_terminals) else {
        return false;
    };
    let status = Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.kde.KWin",
            "/WindowsRunner",
            "org.kde.krunner1",
            "Run",
            "ss",
            id,
            "",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(status, Ok(s) if s.success())
}

fn activate(payload: &Value, secondary: bool, auto_focus: bool) -> bool {
    let name = payload
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return false;
    }
    if tmux_bin().is_none() {
        return false;
    }
    if !secondary && switch_most_recent_client(&name) {
        // Best-effort: if the session is attached in a terminal window,
        // focus that window (requires terminal/tmux title to contain #S).
        if auto_focus && session_has_client(&name) {
            let _ = focus_window_for_session(&name);
        }
        return true;
    }
    let Some(argv) = terminal_attach_argv(&name) else {
        return false;
    };
    if argv.is_empty() {
        return false;
    }
    let ok = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    if ok && !secondary && auto_focus && session_has_client(&name) {
        let _ = focus_window_for_session(&name);
    }
    ok
}

fn delete_session(payload: &Value) -> bool {
    let name = payload
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return false;
    }
    // Refuse attached sessions (could be user's own shell).
    if let Some(out) = run_tmux(&["list-clients", "-F", "#{client_session}"]) {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.lines().any(|l| l.trim() == name) {
                return false;
            }
        }
    }
    let Some(out) = run_tmux(&["kill-session", "-t", name]) else {
        return false;
    };
    out.status.success()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_options_control_mru_behavior() {
        let mut state = State::default();
        let init_req = Request {
            id: 1,
            method: "init".to_string(),
            params: json!({
                "options": {"mru": false, "limit": 5},
                "config": {"mru": false}
            }),
        };
        let resp = handle(&init_req, &mut state);
        assert_eq!(resp.result, Some(json!({"ready": true})));
        assert_eq!(
            state.options.get("mru").and_then(Value::as_bool),
            Some(false)
        );

        let search_req = Request {
            id: 2,
            method: "search".to_string(),
            params: json!({
                "query": "/tmux",
                "options": {"mru": true, "limit": 5}
            }),
        };
        let _ = handle(&search_req, &mut state);
        assert_eq!(
            state.options.get("mru").and_then(Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn parse_proc_stat_handles_spaces_and_parens() {
        let parsed = parse_proc_stat_comm_and_ppid("1234 (tmux: client) S 5678 1234 1234 0 -1");
        assert_eq!(parsed, Some(("tmux: client".to_string(), 5678)));
    }

    #[test]
    fn window_selection_prefers_terminal_and_never_picks_browser() {
        let brave = json!([
            "0_brave_1",
            "Neoscope - Brave",
            "brave-browser",
            100,
            1.0,
            {"subtext": {"data": "Brave Web Browser"}}
        ]);
        let alacritty = json!([
            "0_alacritty_1",
            "Neoscope",
            "Alacritty",
            100,
            0.9,
            {"subtext": {"data": "Alacritty"}}
        ]);
        let marked_alacritty = json!([
            "0_alacritty_2",
            "[tmux] Neoscope",
            "Alacritty",
            100,
            0.8,
            {"subtext": {"data": "Alacritty"}}
        ]);

        // Brave first in KWin list, Alacritty second -> picks Alacritty.
        let entries = [brave.clone(), alacritty.clone()];
        let picked = select_best_window_id(&entries, "Neoscope", &["alacritty".to_string()]);
        assert_eq!(picked, Some("0_alacritty_1"));

        // Marked `[tmux]` window beats unmarked Alacritty window.
        let entries_marked = [brave.clone(), alacritty, marked_alacritty];
        let picked_marked =
            select_best_window_id(&entries_marked, "Neoscope", &["alacritty".to_string()]);
        assert_eq!(picked_marked, Some("0_alacritty_2"));

        // Only Brave present -> returns None instead of focusing Brave.
        let brave_only = [brave];
        assert_eq!(
            select_best_window_id(&brave_only, "Neoscope", &["alacritty".to_string()]),
            None
        );
    }
}
