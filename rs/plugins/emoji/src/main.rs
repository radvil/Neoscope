mod emoji_data;

use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

#[derive(Clone)]
struct Entry {
    ch: String,
    name: String,
    slug: String,
    words: BTreeSet<String>,
}

struct State {
    index: Vec<Entry>,
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut state = State {
        index: build_index(),
    };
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
        "init" => Response::ok(req.id, json!({"ready": true, "count": state.index.len()})),
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(req.id, json!({"items": search(query, &state.index)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let key = if secondary { "code" } else { "value" };
            let value = payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if value.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing value"}));
            }
            let ok = copy_to_clipboard(&value);
            Response::ok(req.id, json!({"ok": ok, "copied": value}))
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn build_index() -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();

    // Aliases first (same as Python).
    let aliases: &[(&str, &str)] = &[
        ("smile", "😄"),
        ("smiling", "😊"),
        ("laugh", "😂"),
        ("joy", "😂"),
        ("heart", "❤️"),
        ("thumbsup", "👍"),
        ("thumbsdown", "👎"),
        ("ok", "👌"),
        ("check", "✅"),
        ("star", "⭐"),
        ("moon", "🌙"),
        ("sun", "☀️"),
        ("coffee", "☕"),
        ("beer", "🍺"),
        ("pizza", "🍕"),
    ];
    for (alias, ch) in aliases {
        entries.push(Entry {
            ch: (*ch).to_string(),
            name: (*alias).to_string(),
            slug: (*alias).to_string(),
            words: alias.split_whitespace().map(|s| s.to_string()).collect(),
        });
    }

    for (cp, name) in emoji_data::EMOJI_DATA {
        let Some(ch) = char::from_u32(*cp) else {
            continue;
        };
        let name_l = name.to_lowercase();
        let slug = slug(&name_l);
        let words = name_l.split_whitespace().map(|s| s.to_string()).collect();
        entries.push(Entry {
            ch: ch.to_string(),
            name: name_l,
            slug,
            words,
        });
    }
    entries
}

fn slug(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join("-")
}

fn extract(query: &str) -> Option<String> {
    let q = query.trim();
    let lowered = q.to_lowercase();
    for prefix in ["/emoji ", "/emo ", "emoji "] {
        if lowered.starts_with(prefix) {
            return Some(q[prefix.len()..].trim().to_string());
        }
    }
    // also accept /emoji: /emo: for convenience
    for prefix in ["/emoji:", "/emo:"] {
        if lowered.starts_with(prefix) {
            return Some(q[prefix.len()..].trim().to_string());
        }
    }
    if lowered.starts_with(':') {
        let rest = &q[1..];
        let rest = rest.trim_end_matches(':').trim();
        return Some(rest.to_string());
    }
    None
}

fn score(entry: &Entry, phrase: &str, terms: &[&str]) -> Option<i32> {
    if entry.name == phrase || entry.slug == phrase {
        return Some(0);
    }
    if entry.name.starts_with(phrase) {
        return Some(1);
    }
    let all = terms.iter().all(|t| entry.words.contains(*t));
    if all {
        return Some(2);
    }
    let any = terms.iter().any(|t| entry.words.contains(*t));
    if any {
        return Some(3);
    }
    None
}

fn search(query: &str, index: &[Entry]) -> Vec<Value> {
    let Some(rest) = extract(query) else {
        return vec![];
    };
    let phrase = rest
        .to_lowercase()
        .replace(['_', '-'], " ")
        .trim()
        .to_string();
    if phrase.is_empty() {
        return vec![];
    }
    let terms: Vec<&str> = phrase.split_whitespace().collect();
    let mut scored: Vec<(i32, String, &Entry)> = Vec::new();
    for entry in index {
        if let Some(s) = score(entry, &phrase, &terms) {
            scored.push((s, entry.name.clone(), entry));
        }
    }
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut results = Vec::new();
    for (_, _, entry) in scored.into_iter().take(12) {
        let slug = &entry.slug;
        let title_name = title_case(&entry.name);
        results.push(json!({
            "kind": "emoji",
            "plugin": "emoji",
            "provider": "emoji",
            "title": format!("{} {}", entry.ch, title_name),
            "subtitle": "Emoji · Enter: copy emoji · Alt+Enter: copy shortcode",
            "icon": "emoji.svg",
            "searchBarIcon": "emoji.svg",
            "uiSlot": "",
            "payload": {"value": entry.ch, "code": format!(":{slug}:")},
            "actions": []
        }));
    }
    results
}

fn title_case(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            for c in first.to_uppercase() {
                out.push(c);
            }
            for c in chars {
                out.push(c);
            }
        }
    }
    out
}

fn copy_to_clipboard(text: &str) -> bool {
    let mut tools: Vec<(&str, Vec<&str>)> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tools.push(("wl-copy", Vec::new()));
    }
    tools.push(("xclip", vec!["-selection", "clipboard"]));
    tools.push(("xsel", vec!["--clipboard", "--input"]));
    for (bin, args) in tools {
        let mut child = match Command::new(bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(mut stdin) = child.stdin.take() {
            if stdin.write_all(text.as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(_) => break false,
            }
        };
        if ok {
            return true;
        }
    }
    false
}
