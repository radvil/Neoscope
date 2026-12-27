//! Index of launchable applications from XDG `.desktop` files.
//!
//! Mirrors `src/backend/apps.py`'s shape with the Audit fixes:
//! precedence is user dir first, then `XDG_DATA_DIRS` in order, first
//! entry wins (BUG-08); deduplication is by desktop file ID, not by name
//! (BUG-06); a `NoDisplay`/`Hidden` entry hides lower-precedence entries
//! with the same ID (BUG-05); `Hidden` is honored and `Terminal` is
//! recorded (BUG-07).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// One launchable desktop application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    /// Desktop file ID (path relative to its `applications` dir, `/` -> `-`).
    pub id: String,
    /// Display name (`Name`).
    pub name: String,
    /// Cleaned Exec line, tokens re-quoted and space-joined.
    pub exec: String,
    /// Cleaned Exec tokens (field codes removed), for shell-free launching.
    pub exec_tokens: Vec<String>,
    /// Icon name or path (`Icon`, default `application-x-executable`).
    pub icon: String,
    /// Whether the app wants a terminal (`Terminal`, default `false`).
    pub terminal: bool,
}

/// XDG applications directories in precedence order (first wins): the
/// user data dir, then each `XDG_DATA_DIRS` entry (default
/// `/usr/local/share:/usr/share`).
pub fn app_dirs() -> Vec<PathBuf> {
    let data_home = match std::env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home_dir().join(".local/share"),
    };
    let data_dirs_var = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    let mut dirs: Vec<PathBuf> = data_dirs_var
        .split(':')
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join("applications"))
        .collect();
    dirs.insert(0, data_home.join("applications"));
    dirs
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Load launchable apps from the XDG applications directories.
pub fn load_desktop_apps() -> Vec<DesktopEntry> {
    load_from_dirs(&app_dirs())
}

/// Load launchable apps from `dirs` in precedence order (first wins).
pub fn load_from_dirs(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        let mut files = Vec::new();
        collect_desktop_files(dir, &mut files);
        files.sort();

        for path in files {
            let Some(entry) = parse_desktop_file(&path) else {
                continue;
            };
            let id = desktop_id(dir, &path);
            if seen.contains(&id) {
                continue;
            }

            // A NoDisplay/Hidden entry hides lower-precedence entries
            // with the same ID instead of merely skipping itself.
            if parse_bool(entry.get("NoDisplay")) || parse_bool(entry.get("Hidden")) {
                seen.insert(id);
                continue;
            }
            if entry.get("Type").map_or("Application", String::as_str) != "Application" {
                continue;
            }
            let (Some(name), Some(exec_raw)) = (
                entry.get("Name").filter(|s| !s.is_empty()),
                entry.get("Exec").filter(|s| !s.is_empty()),
            ) else {
                continue;
            };
            // A stale entry whose binary is gone must not shadow a
            // working entry with the same ID (matches Python TryExec).
            if let Some(try_exec) = entry.get("TryExec").filter(|s| !s.is_empty()) {
                if !binary_exists(try_exec) {
                    continue;
                }
            }
            let cleaned = clean_exec_tokens(&split_exec(exec_raw));
            if cleaned.is_empty() {
                continue;
            }
            let Some(binary) = exec_binary(&cleaned) else {
                continue;
            };
            if !binary_exists(binary) {
                continue;
            }

            seen.insert(id.clone());
            apps.push(DesktopEntry {
                id,
                name: name.clone(),
                exec: shlex_join(&cleaned),
                exec_tokens: cleaned,
                icon: entry
                    .get("Icon")
                    .cloned()
                    .unwrap_or_else(|| "application-x-executable".to_string()),
                terminal: parse_bool(entry.get("Terminal")),
            });
        }
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn collect_desktop_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "desktop") {
            out.push(path);
        }
    }
}

fn desktop_id(dir: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(dir).unwrap_or(path);
    relative.to_string_lossy().replace('/', "-")
}

/// Parse the `[Desktop Entry]` section into a key/value map.
fn parse_desktop_file(path: &Path) -> Option<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut entry = HashMap::new();
    let mut in_section = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = section.trim() == "Desktop Entry";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            entry.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    Some(entry)
}

fn parse_bool(value: Option<&String>) -> bool {
    value.is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn binary_exists(token: &str) -> bool {
    if token.contains('/') {
        return Path::new(token).exists();
    }
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(token);
        candidate.is_file() && is_executable(&candidate)
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Split an Exec line honoring single/double quotes (POSIX `shlex`-like);
/// unbalanced quotes fall back to plain whitespace splitting, as in Python.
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

const FIELD_CODES: &[char] = &[
    'f', 'F', 'u', 'U', 'd', 'D', 'n', 'N', 'i', 'i', 'c', 'k', 'v', 'm',
];

/// Drop desktop-entry field codes and Flatpak forwarding markers.
fn clean_exec_tokens(tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .filter(|tok| {
            let tok = tok.as_str();
            !(tok == "@@" || tok == "@@u" || tok.starts_with('%') || has_field_code(tok))
        })
        .cloned()
        .collect()
}

fn has_field_code(token: &str) -> bool {
    let mut chars = token.chars();
    while let Some(c) = chars.next() {
        if c == '%' && chars.next().is_some_and(|n| FIELD_CODES.contains(&n)) {
            return true;
        }
    }
    false
}

/// Binary token of a cleaned Exec line, skipping a leading `env` (and its
/// `-i`/`VAR=value` arguments), mirroring Python `_exec_binary`.
fn exec_binary(tokens: &[String]) -> Option<&str> {
    let mut i = 0;
    if !tokens.is_empty()
        && Path::new(&tokens[0])
            .file_name()
            .is_some_and(|n| n == "env")
    {
        i = 1;
        while i < tokens.len() && (tokens[i] == "-i" || tokens[i].contains('=')) {
            i += 1;
        }
    }
    tokens.get(i).map(String::as_str)
}

fn shlex_join(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|tok| {
            if tok.is_empty() || tok.contains([' ', '\t', '"', '\'']) {
                format!("\"{}\"", tok.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                tok.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rank apps by query, mirroring `Backend.search` in `daemon.py`:
/// name starts-with (0) > name contains (1) > exec contains (2), ties by
/// lowercase name. Empty/whitespace query returns no results.
pub fn search_apps(apps: &[DesktopEntry], query: &str, limit: usize) -> Vec<DesktopEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut scored: Vec<(u8, &DesktopEntry)> = Vec::new();
    for app in apps {
        let name = app.name.to_lowercase();
        let exec = app.exec.to_lowercase();
        let score = if name.starts_with(&q) {
            0
        } else if name.contains(&q) {
            1
        } else if exec.contains(&q) {
            2
        } else {
            continue;
        };
        scored.push((score, app));
    }
    scored.sort_by(|(sa, a), (sb, b)| {
        sa.cmp(sb)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, app)| app.clone())
        .collect()
}
