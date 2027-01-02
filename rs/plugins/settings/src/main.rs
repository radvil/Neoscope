use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
struct SettingEntry {
    module: String,
    name: String,
    comment: String,
    keywords: Vec<String>,
    icon: String,
    argv: Vec<String>,
}

#[derive(Default)]
struct State {
    command_remainder: Option<String>,
    prefixes: Vec<String>,
    options: Value,
    entries: Option<Vec<SettingEntry>>,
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
            state.entries = None;
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            let Some(rest) = extract(query, &state.prefixes, state.command_remainder.as_deref())
            else {
                return Response::ok(req.id, json!({"items": []}));
            };
            let limit = state
                .options
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(12)
                .max(1) as usize;
            let entries = state.entries.get_or_insert_with(load_entries);
            Response::ok(req.id, json!({"items": search(&rest, entries, limit)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let result = activate(&payload);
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

fn extract(query: &str, prefixes: &[String], remainder: Option<&str>) -> Option<String> {
    if let Some(rest) = remainder {
        return Some(rest.to_string());
    }
    neoscope_plugin_sdk::extract_prefix(query, prefixes)
}

fn search(query: &str, entries: &[SettingEntry], limit: usize) -> Vec<Value> {
    let q = query.trim().to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(u8, &SettingEntry)> = Vec::new();
    for entry in entries {
        let name = entry.name.to_lowercase();
        let comment = entry.comment.to_lowercase();
        let keywords = entry.keywords.join(" ").to_lowercase();
        let module = entry.module.to_lowercase();
        let hay = format!("{name} {comment} {keywords} {module}");
        if !terms.is_empty() && !terms.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let score = if q.is_empty() {
            1
        } else if name.starts_with(&q) {
            0
        } else if name.contains(&q) {
            1
        } else if comment.contains(&q) || keywords.contains(&q) {
            2
        } else {
            3
        };
        scored.push((score, entry));
    }
    scored.sort_by(|(sa, a), (sb, b)| {
        sa.cmp(sb).then_with(|| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.module.cmp(&b.module))
        })
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, entry)| {
            let subtitle = if entry.comment.trim().is_empty() {
                format!("System Settings · {}", entry.module)
            } else {
                format!("System Settings · {}", entry.comment)
            };
            json!({
                "kind": "setting",
                "plugin": "settings",
                "provider": "settings",
                "title": entry.name,
                "subtitle": subtitle,
                "icon": entry.icon,
                "searchBarIcon": "preferences-system",
                "uiSlot": "",
                "launch": {"completion": "window"},
                "payload": {
                    "module": entry.module,
                    "argv": entry.argv,
                },
                "actions": []
            })
        })
        .collect()
}

fn activate(payload: &Value) -> Value {
    let argv: Vec<String> = payload
        .get("argv")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let argv = if argv.is_empty() {
        payload
            .get("module")
            .and_then(Value::as_str)
            .filter(|m| !m.trim().is_empty())
            .map(|m| vec!["systemsettings".to_string(), m.to_string()])
            .unwrap_or_default()
    } else {
        argv
    };
    let Some((prog, args)) = argv.split_first() else {
        return json!({"ok": false, "error": "missing settings module"});
    };
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            json!({"ok": true})
        }
        Err(e) => json!({"ok": false, "error": format!("failed to launch '{prog}': {e}")}),
    }
}

fn load_entries() -> Vec<SettingEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();
    for dir in application_dirs() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = read
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("kcm") && n.ends_with(".desktop"))
            })
            .collect();
        files.sort();
        for path in files {
            let Some(entry) = parse_desktop_entry(&path) else {
                continue;
            };
            if seen.insert(entry.module.clone()) {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.module.cmp(&b.module))
    });
    entries
}

fn application_dirs() -> Vec<PathBuf> {
    let data_home = match std::env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local/share"),
    };
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    let mut bases = vec![data_home];
    bases.extend(
        data_dirs
            .split(':')
            .filter(|p| !p.is_empty())
            .map(PathBuf::from),
    );
    let mut dirs = Vec::new();
    for base in bases {
        dirs.push(base.join("applications"));
        dirs.push(base.join("kservices5"));
    }
    dirs
}

fn parse_desktop_entry(path: &Path) -> Option<SettingEntry> {
    let module = path.file_stem()?.to_str()?.to_string();
    if !module.starts_with("kcm") {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let map = parse_desktop_file(&text);
    if map
        .get("Hidden")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    {
        return None;
    }
    let name = localized_value(&map, "Name")?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let comment = localized_value(&map, "Comment")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let keywords = localized_value(&map, "Keywords")
        .map(|s| {
            s.split(';')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let icon = map
        .get("Icon")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("preferences-system")
        .to_string();
    let exec = map.get("Exec")?.trim();
    let argv: Vec<String> = split_exec(exec)
        .into_iter()
        .filter(|t| !t.starts_with('%'))
        .collect();
    if argv.is_empty() {
        return None;
    }
    Some(SettingEntry {
        module,
        name,
        comment,
        keywords,
        icon,
        argv,
    })
}

fn parse_desktop_file(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut in_desktop_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_desktop_entry = section.trim() == "Desktop Entry";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

fn locale_candidates(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "C" || raw == "POSIX" {
        return Vec::new();
    }
    let no_encoding = raw.split('.').next().unwrap_or(raw);
    let mut out = Vec::new();
    if let Some((base, modifier)) = no_encoding.split_once('@') {
        out.push(format!("{base}@{modifier}"));
        out.push(base.to_string());
    } else {
        out.push(no_encoding.to_string());
    }
    if let Some((lang, _)) = no_encoding.split_once('_') {
        out.push(lang.to_string());
    }
    out.dedup();
    out
}

fn current_locale_candidates() -> Vec<String> {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let candidates = locale_candidates(&val);
            if !candidates.is_empty() {
                return candidates;
            }
        }
    }
    Vec::new()
}

fn localized_value(map: &HashMap<String, String>, key: &str) -> Option<String> {
    for locale in current_locale_candidates() {
        if let Some(value) = map.get(&format!("{key}[{locale}]")) {
            return Some(value.clone());
        }
    }
    map.get(key).cloned()
}

fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut has_current = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if has_current {
                    tokens.push(std::mem::take(&mut current));
                    has_current = false;
                }
            }
            '\'' => {
                has_current = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(other) => current.push(other),
                        None => return exec.split_whitespace().map(str::to_string).collect(),
                    }
                }
            }
            '"' => {
                has_current = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(escaped) => current.push(escaped),
                            None => return exec.split_whitespace().map(str::to_string).collect(),
                        },
                        Some(other) => current.push(other),
                        None => return exec.split_whitespace().map(str::to_string).collect(),
                    }
                }
            }
            '\\' => {
                has_current = true;
                match chars.next() {
                    Some(escaped) => current.push(escaped),
                    None => current.push('\\'),
                }
            }
            _ => {
                has_current = true;
                current.push(c);
            }
        }
    }
    if has_current {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(module: &str, name: &str, comment: &str, keywords: &[&str]) -> SettingEntry {
        SettingEntry {
            module: module.to_string(),
            name: name.to_string(),
            comment: comment.to_string(),
            keywords: keywords.iter().map(|s| s.to_string()).collect(),
            icon: "preferences-system".to_string(),
            argv: vec!["systemsettings".to_string(), module.to_string()],
        }
    }

    #[test]
    fn desktop_entry_parses_localized_name_and_exec() {
        let dir =
            std::env::temp_dir().join(format!("neoscope-settings-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("kcm_kwinrules.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nNoDisplay=true\nExec=systemsettings kcm_kwinrules\nIcon=preferences-system-windows-actions\nName=Window Rules\nComment=Individual Window Behavior\nKeywords=window;rules;\n",
        )
        .unwrap();
        let parsed = parse_desktop_entry(&path).unwrap();
        assert_eq!(parsed.module, "kcm_kwinrules");
        assert_eq!(parsed.name, "Window Rules");
        assert_eq!(parsed.comment, "Individual Window Behavior");
        assert_eq!(parsed.keywords, vec!["window", "rules"]);
        assert_eq!(parsed.argv, vec!["systemsettings", "kcm_kwinrules"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_matches_window_rules_query() {
        let entries = vec![
            entry(
                "kcm_kwinrules",
                "Window Rules",
                "Individual Window Behavior",
                &["window", "rules"],
            ),
            entry(
                "kcm_kwinoptions",
                "Window Behavior",
                "Configure window actions",
                &["window"],
            ),
            entry(
                "kcm_style",
                "Application Style",
                "Choose application style",
                &[],
            ),
        ];
        let items = search("Window rules", &entries, 12);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], "Window Rules");
        assert_eq!(items[0]["kind"], "setting");
        assert_eq!(items[0]["launch"]["completion"], "window");
        assert_eq!(items[0]["payload"]["module"], "kcm_kwinrules");
    }

    #[test]
    fn search_returns_empty_for_unmatched_query() {
        let entries = vec![entry("kcm_style", "Application Style", "", &[])];
        assert!(search("zzzz-no-match", &entries, 12).is_empty());
    }
}
