mod emoji_data;

use std::collections::BTreeSet;

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Clone)]
struct Entry {
    ch: String,
    name: String,
    slug: String,
    words: BTreeSet<String>,
}

struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    index: Vec<Entry>,
}

fn main() {
    let mut state = State {
        command_remainder: None,
        prefixes: Vec::new(),
        index: build_index(),
    };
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
        "init" => Response::ok(req.id, json!({"ready": true, "count": state.index.len()})),
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(
                req.id,
                json!({"items": search(query, &state.index, &state.prefixes, state.command_remainder.as_deref())}),
            )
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

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.trim_end_matches(':').trim().to_string());
    }
    if let Some(rest) = neoscope_plugin_sdk::extract_prefix(query, prefixes) {
        return Some(rest.trim_end_matches(':').trim().to_string());
    }
    let q = query.trim();
    let lowered = q.to_lowercase();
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

fn search(
    query: &str,
    index: &[Entry],
    prefixes: &[String],
    remainder: Option<&str>,
) -> Vec<Value> {
    let Some(rest) = extract(query, prefixes, remainder) else {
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
    neoscope_plugin_sdk::copy_to_clipboard(text)
}
