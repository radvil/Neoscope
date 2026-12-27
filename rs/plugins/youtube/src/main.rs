use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

const DEFAULT_URL: &str = "https://www.youtube.com/results?search_query={query}";

struct State {
    options: Value,
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut state = State { options: json!({}) };
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match decode_line(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    json!({"id":0,"error":{"code":"bad_request","message":e.to_string()}})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        let resp = handle(&req, &mut state);
        let out = match encode_line(&resp) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if stdout.write_all(out.as_bytes()).is_err() {
            break;
        }
        if stdout.flush().is_err() {
            break;
        }
        if req.method == "shutdown" {
            break;
        }
    }
}

fn handle(req: &Request, state: &mut State) -> Response {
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
            Response::ok(req.id, json!({"items": search(query)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let options = req
                .params
                .get("options")
                .cloned()
                .unwrap_or_else(|| state.options.clone());
            let query = payload
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if query.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing query"}));
            }
            let template = options
                .get("url")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(DEFAULT_URL);
            let url = template.replace("{query}", &quote_plus(&query));
            let result = open_url(&url, secondary);
            Response::ok(req.id, result)
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

const PREFIXES: &[&str] = &["/yt ", "/youtube ", "/yt:", "/youtube:"];

fn strip_prefix(query: &str) -> Option<String> {
    let q = query.trim();
    let lowered = q.to_lowercase();
    for prefix in PREFIXES {
        if lowered.starts_with(prefix) {
            return Some(q[prefix.len()..].trim().to_string());
        }
    }
    None
}

fn search(query: &str) -> Vec<Value> {
    let Some(rest) = strip_prefix(query) else {
        return vec![];
    };
    if rest.is_empty() {
        return vec![];
    }
    vec![json!({
        "kind": "web",
        "plugin": "youtube",
        "provider": "youtube",
        "title": format!("Search YouTube for \"{rest}\""),
        "subtitle": "youtube.com · Enter: open · Alt+Enter: private window",
        "icon": "youtube.svg",
        "searchBarIcon": "youtube.svg",
        "uiSlot": "",
        "payload": {"query": rest},
        "actions": []
    })]
}

fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(hex_upper((b >> 4) & 0xF));
                out.push(hex_upper(b & 0xF));
            }
        }
    }
    out
}

fn hex_upper(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'A' + (n - 10)) as char,
        _ => '0',
    }
}

fn open_url(url: &str, private: bool) -> Value {
    let mut argv = default_browser_argv().unwrap_or_else(|| vec!["xdg-open".to_string()]);
    let browser = argv
        .first()
        .cloned()
        .unwrap_or_else(|| "xdg-open".to_string());
    let mut private_flag_used: Option<String> = None;
    if private {
        if let Some(flag) = private_flag(&browser) {
            if !argv.is_empty() {
                argv.insert(1, flag.clone());
                private_flag_used = Some(flag);
            }
        } else {
            eprintln!(
                "neoscope-plugin-youtube: private mode unsupported for {}; opening normally",
                browser
            );
        }
    }
    argv.push(url.to_string());

    let dry_run = matches!(
        std::env::var("NEOSCOPE_PLUGIN_DRY_RUN").as_deref(),
        Ok("1") | Ok("true")
    );
    if dry_run {
        eprintln!("neoscope-plugin-youtube: dry-run argv={:?}", argv);
        return json!({
            "ok": true,
            "dry_run": true,
            "argv": argv,
            "url": url,
            "private": private,
            "private_flag": private_flag_used,
        });
    }

    eprintln!("neoscope-plugin-youtube: launching argv={:?}", argv);
    let mut cmd = Command::new(&argv[0]);
    if argv.len() > 1 {
        cmd.args(&argv[1..]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(_) => {
            json!({"ok": true, "argv": argv, "url": url, "private": private, "private_flag": private_flag_used})
        }
        Err(e) => {
            json!({"ok": false, "error": e.to_string(), "argv": argv, "url": url, "private": private})
        }
    }
}

fn private_flag(executable: &str) -> Option<String> {
    let name = Path::new(executable)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(executable)
        .to_lowercase();
    let rules: &[(&[&str], &str)] = &[
        (&["firefox", "librewolf", "zen", "waterfox"], "-private"),
        (
            &["chromium", "chrome", "brave", "vivaldi", "edge"],
            "--incognito",
        ),
    ];
    for (fragments, flag) in rules {
        if fragments.iter().any(|f| name.contains(f)) {
            return Some((*flag).to_string());
        }
    }
    None
}

fn default_browser_argv() -> Option<Vec<String>> {
    if let Ok(browser_env) = std::env::var("BROWSER") {
        if !browser_env.trim().is_empty() {
            if let Some(argv) = split_command(&browser_env) {
                let argv: Vec<String> = argv.into_iter().filter(|tok| !tok.contains('%')).collect();
                if !argv.is_empty() {
                    return Some(argv);
                }
            }
        }
    }
    let desktop_id = default_web_browser_id()?;
    let desktop = find_desktop_file(&desktop_id)?;
    let argv = desktop_exec(&desktop);
    if argv.is_empty() {
        None
    } else {
        Some(argv)
    }
}

fn default_web_browser_id() -> Option<String> {
    let out = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

fn app_dirs() -> Vec<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share"))
                .unwrap_or_else(|| PathBuf::from(".local/share"))
        });
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    let mut dirs: Vec<PathBuf> = data_dirs
        .split(':')
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join("applications"))
        .collect();
    dirs.push(data_home.join("applications"));
    dirs
}

fn find_desktop_file(desktop_id: &str) -> Option<PathBuf> {
    for dir in app_dirs().into_iter().rev() {
        let candidate = dir.join(desktop_id);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn desktop_exec(path: &Path) -> Vec<String> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return vec![],
    };
    let mut in_desktop_entry = false;
    let mut exec_line: Option<String> = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if in_desktop_entry {
            if let Some(rest) = line.strip_prefix("Exec=") {
                exec_line = Some(rest.to_string());
                break;
            }
        }
    }
    let Some(exec_line) = exec_line else {
        return vec![];
    };
    split_command(&exec_line)
        .unwrap_or_default()
        .into_iter()
        .filter(|tok| !tok.contains('%'))
        .collect()
}

fn split_command(s: &str) -> Option<Vec<String>> {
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
                    } else {
                        cur.push('\\');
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
    if let Some(q) = quote {
        // unmatched quote; best effort: include literal
        let _ = q;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Some(out)
}
