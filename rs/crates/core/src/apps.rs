//! Index of launchable applications from XDG `.desktop` files.
//!
//! Precedence: user dir first, then `XDG_DATA_DIRS` in order, first
//! entry wins (BUG-08); deduplication is by desktop file ID, not by name
//! (BUG-06); a `NoDisplay`/`Hidden` entry hides lower-precedence entries
//! with the same ID (BUG-05); `Hidden` is honored and `Terminal` is
//! recorded (BUG-07).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{mpsc, Mutex, OnceLock};

use serde_json::Value;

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
    /// Lowercased `name` for fast search matching.
    pub name_lower: String,
    /// Lowercased `exec` for fast search matching.
    pub exec_lower: String,
}

struct PathCache {
    dirs: Vec<PathBuf>,
    results: HashMap<String, bool>,
}

impl PathCache {
    fn new() -> Self {
        let dirs = std::env::var_os("PATH")
            .map(|paths| std::env::split_paths(&paths).collect())
            .unwrap_or_default();
        Self {
            dirs,
            results: HashMap::new(),
        }
    }

    fn binary_exists(&mut self, token: &str) -> bool {
        if token.contains('/') {
            return Path::new(token).exists();
        }
        if let Some(found) = self.results.get(token) {
            return *found;
        }
        let found = self.dirs.iter().any(|dir| {
            let candidate = dir.join(token);
            candidate.is_file() && is_executable(&candidate)
        });
        self.results.insert(token.to_string(), found);
        found
    }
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

/// Count launchable desktop entries without constructing `DesktopEntry` values.
pub fn count_desktop_apps() -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    let mut path_cache = PathCache::new();
    let mut count = 0usize;
    for dir in app_dirs() {
        if !dir.exists() {
            continue;
        }
        let mut files = Vec::new();
        collect_desktop_files(&dir, &mut files);
        files.sort();
        for path in files {
            let Some(entry) = parse_desktop_file(&path) else {
                continue;
            };
            let id = desktop_id(&dir, &path);
            if seen.contains(&id) {
                continue;
            }
            if parse_bool(entry.get("NoDisplay")) || parse_bool(entry.get("Hidden")) {
                seen.insert(id);
                continue;
            }
            if entry.get("Type").map_or("Application", String::as_str) != "Application" {
                continue;
            }
            if entry.get("Name").is_none_or(|s| s.is_empty())
                || entry.get("Exec").is_none_or(|s| s.is_empty())
            {
                continue;
            }
            let Some(exec_raw) = entry.get("Exec").filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(try_exec) = entry.get("TryExec").filter(|s| !s.is_empty()) {
                if !path_cache.binary_exists(try_exec) {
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
            if !path_cache.binary_exists(binary) {
                continue;
            }
            seen.insert(id);
            count += 1;
        }
    }
    count
}

/// Load launchable apps from `dirs` in precedence order (first wins).
pub fn load_from_dirs(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut apps = Vec::new();
    let mut path_cache = PathCache::new();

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
                if !path_cache.binary_exists(try_exec) {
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
            if !path_cache.binary_exists(binary) {
                continue;
            }

            seen.insert(id.clone());
            let exec = shlex_join(&cleaned);
            apps.push(DesktopEntry {
                id,
                name: name.clone(),
                exec_lower: exec.to_lowercase(),
                name_lower: name.to_lowercase(),
                exec,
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
    let mut visited = HashSet::new();
    collect_desktop_files_inner(dir, out, &mut visited);
}

fn collect_desktop_files_inner(dir: &Path, out: &mut Vec<PathBuf>, visited: &mut HashSet<PathBuf>) {
    let Ok(canonical) = std::fs::canonicalize(dir) else {
        return;
    };
    if !visited.insert(canonical) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_files_inner(&path, out, visited);
        } else if path.extension().is_some_and(|e| e == "desktop") {
            out.push(path);
        }
    }
}

fn desktop_id(dir: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(dir).unwrap_or(path);
    relative.to_string_lossy().replace('/', "-")
}

/// Load a single `.desktop` file as a launchable entry (no XDG dedup).
/// Used for manual launch checks.
pub fn load_entry_from_file(path: &Path) -> Option<DesktopEntry> {
    let entry = parse_desktop_file(path)?;
    if parse_bool(entry.get("NoDisplay")) || parse_bool(entry.get("Hidden")) {
        return None;
    }
    if entry.get("Type").map_or("Application", String::as_str) != "Application" {
        return None;
    }
    let name = entry.get("Name").filter(|s| !s.is_empty())?.clone();
    let exec_raw = entry.get("Exec").filter(|s| !s.is_empty())?;
    if let Some(try_exec) = entry.get("TryExec").filter(|s| !s.is_empty()) {
        if !binary_exists(try_exec) {
            return None;
        }
    }
    let cleaned = clean_exec_tokens(&split_exec(exec_raw));
    if cleaned.is_empty() {
        return None;
    }
    let binary = exec_binary(&cleaned)?;
    if !binary_exists(binary) {
        return None;
    }
    let id = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("entry.desktop")
        .to_string();
    let exec = shlex_join(&cleaned);
    Some(DesktopEntry {
        id,
        name_lower: name.to_lowercase(),
        exec_lower: exec.to_lowercase(),
        name,
        exec,
        exec_tokens: cleaned,
        icon: entry
            .get("Icon")
            .cloned()
            .unwrap_or_else(|| "application-x-executable".to_string()),
        terminal: parse_bool(entry.get("Terminal")),
    })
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
        let score = if app.name_lower.starts_with(&q) {
            0
        } else if app.name_lower.contains(&q) {
            1
        } else if app.exec_lower.contains(&q) {
            2
        } else {
            continue;
        };
        scored.push((score, app));
    }
    scored.sort_by(|(sa, a), (sb, b)| sa.cmp(sb).then_with(|| a.name_lower.cmp(&b.name_lower)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, app)| app.clone())
        .collect()
}

/// Build the argv used to launch `entry` without a shell. For terminal
/// apps this wraps the command with a terminal emulator.
pub fn launch_argv(entry: &DesktopEntry) -> Result<Vec<String>, String> {
    if entry.exec_tokens.is_empty() {
        return Err(format!("app '{}' has no exec command", entry.name));
    }
    if entry.terminal {
        terminal_argv(&entry.exec_tokens)
    } else {
        Ok(entry.exec_tokens.clone())
    }
}

/// Launch `entry` directly (no shell). Terminal apps are wrapped in a
/// terminal emulator. The child is spawned in a new process group and
/// detached from stdio. Returns the spawned pid; a background waiter
/// reaps the child to avoid zombie accumulation.
pub fn launch_entry(entry: &DesktopEntry) -> Result<u32, String> {
    let argv = launch_argv(entry)?;
    let child = spawn_argv(&argv)?;
    let pid = child.id();
    reap_child(child);
    Ok(pid)
}

/// Hand `child` to the shared background reaper so it is waited on when
/// it exits instead of lingering as a zombie. Used by `/cmd` spawns too.
pub(crate) fn reap_child(child: Child) {
    static REAPER: OnceLock<Mutex<mpsc::Sender<Child>>> = OnceLock::new();
    let sender = REAPER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Child>();
        std::thread::spawn(move || {
            let mut children: Vec<Child> = Vec::new();
            loop {
                match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(child) => children.push(child),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                while let Ok(child) = rx.try_recv() {
                    children.push(child);
                }
                children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
            }
        });
        Mutex::new(tx)
    });
    let sender = sender.lock().unwrap_or_else(|e| e.into_inner());
    let _ = sender.send(child);
}

fn spawn_argv(argv: &[String]) -> Result<std::process::Child, String> {
    let (prog, args) = argv
        .split_first()
        .ok_or_else(|| "empty launch argv".to_string())?;
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn()
        .map_err(|e| format!("failed to launch '{prog}': {e}"))
}

fn terminal_argv(cmd: &[String]) -> Result<Vec<String>, String> {
    let term = find_terminal().ok_or_else(|| {
        "no terminal emulator found (set $TERMINAL or install xdg-terminal-exec/xterm)".to_string()
    })?;
    let name = Path::new(&term)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(term.as_str())
        .to_string();
    let mut argv = vec![term];
    match name.as_str() {
        "gnome-terminal" | "kgx" => argv.push("--".to_string()),
        "xdg-terminal-exec" => {}
        _ => argv.push("-e".to_string()),
    }
    argv.extend(cmd.iter().cloned());
    Ok(argv)
}

fn find_terminal() -> Option<String> {
    if let Some(term) = std::env::var_os("TERMINAL") {
        if !term.is_empty() {
            let s = term.to_string_lossy().to_string();
            if binary_exists(&s) {
                return Some(s);
            }
        }
    }
    for candidate in [
        "xdg-terminal-exec",
        "x-terminal-emulator",
        "kitty",
        "alacritty",
        "footclient",
        "foot",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "wezterm",
        "xterm",
    ] {
        if binary_exists(candidate) {
            return Some(candidate.to_string());
        }
    }
    None
}

/// One live top-level window as reported by KWin's WindowsRunner.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowInfo {
    /// KWin WindowsRunner window id.
    pub id: String,
    /// Window title (without any `" - App"` suffix).
    pub title: String,
    /// Application/class name reported by KWin.
    pub app: String,
}

/// Lookup key: lowercase alphanumerics only, so `"Google Chrome"`,
/// `"Google-chrome"` and `"google_chrome"` all compare equal.
fn window_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn app_window_keys(app: &DesktopEntry) -> (String, String, String) {
    let name_key = window_key(&app.name);
    let exec_key = exec_binary(&app.exec_tokens)
        .and_then(|bin| Path::new(bin).file_name())
        .and_then(|n| n.to_str())
        .map(window_key)
        .unwrap_or_default();
    // KWin reports reverse-DNS app ids for some apps (e.g. "org.kde.dolphin"
    // for Dolphin); the desktop file id ("org.kde.dolphin.desktop") matches
    // that directly. Spaces in the id normalize the same way.
    let id_key = window_key(
        app.id
            .trim()
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".desktop"),
    );
    (name_key, exec_key, id_key)
}

/// Pick the top-ranked live window belonging to `app` from a snapshot.
///
/// Matching compares normalized keys of the desktop entry (name, desktop
/// file id, exec basename) against the window's application/class name, and
/// also against the last dot segment of reverse-DNS window classes like
/// `org.kde.dolphin` (so `Dolphin`, `dolphin` and `org.kde.dolphin` all
/// resolve). Returns the first best match, preserving snapshot order on ties.
pub fn match_window<'a>(windows: &'a [WindowInfo], app: &DesktopEntry) -> Option<&'a WindowInfo> {
    let (name_key, exec_key, id_key) = app_window_keys(app);
    if name_key.is_empty() && exec_key.is_empty() && id_key.is_empty() {
        return None;
    }
    let mut best: Option<(u8, &WindowInfo)> = None;
    for win in windows {
        let app_key = window_key(&win.app);
        let tail_key = win
            .app
            .rsplit('.')
            .next()
            .map(window_key)
            .unwrap_or_default();
        let score = if (!name_key.is_empty() && app_key == name_key)
            || (!id_key.is_empty() && app_key == id_key)
        {
            4
        } else if !exec_key.is_empty() && app_key == exec_key {
            3
        } else if (!name_key.is_empty() && tail_key == name_key)
            || (!exec_key.is_empty() && tail_key == exec_key)
        {
            2
        } else if !name_key.is_empty() && app_key.is_empty() {
            // Some windows (e.g. Brave Origin via WindowsRunner) report an
            // empty app/class; fall back to title containing the app name.
            let title_key = window_key(&win.title);
            if !title_key.is_empty() && title_key.contains(&name_key) {
                1
            } else {
                continue;
            }
        } else {
            continue;
        };
        let better = match best {
            Some((best_score, _)) => score > best_score,
            None => true,
        };
        if better {
            best = Some((score, win));
        }
    }
    best.map(|(_, win)| win)
}

/// Raw WindowsRunner match entries (one busctl call). Empty when KWin
/// is unreachable. Shared by [`window_snapshot`] and desktop counting
/// so a panel-open prefetch costs a single subprocess.
pub fn runner_entries() -> Vec<Value> {
    let out = match std::process::Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "call",
            "org.kde.KWin",
            "/WindowsRunner",
            "org.kde.krunner1",
            "Match",
            "s",
            "",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    {
        Ok(out) => out,
        Err(_) => return Vec::new(),
    };
    if !out.status.success() {
        return Vec::new();
    }
    let payload: Value = match serde_json::from_slice(&out.stdout) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    payload
        .get("data")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Query KWin's WindowsRunner for all live windows (KDE Plasma only;
/// returns an empty list elsewhere or when KWin is unreachable).
pub fn window_snapshot() -> Vec<WindowInfo> {
    parse_window_entries(&runner_entries())
}

/// Count virtual desktops from raw runner entries: one entry per
/// desktop (`8_*` ids / "Switch to desktop …" subtext).
pub fn desktop_count_from_entries(entries: &[Value]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let Some(arr) = entry.as_array() else {
            continue;
        };
        let id = arr.first().and_then(Value::as_str).unwrap_or("");
        let subtext = arr
            .get(5)
            .and_then(|p| p.get("subtext"))
            .and_then(|o| o.get("data"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !id.is_empty()
            && (id.starts_with("8_") || subtext.to_lowercase().starts_with("switch to desktop"))
        {
            seen.insert(id.to_string());
        }
    }
    seen.len()
}

/// Parse `busctl` output of `/KWin currentDesktop` (e.g. `"i 2"`).
pub fn parse_current_desktop_output(text: &str) -> Option<i32> {
    text.split_whitespace().next_back()?.parse::<i32>().ok()
}

/// Current virtual desktop (1-based), 0 when unavailable.
pub fn current_desktop() -> i32 {
    let out = match std::process::Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.kde.KWin",
            "/KWin",
            "org.kde.KWin",
            "currentDesktop",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    {
        Ok(out) => out,
        Err(_) => return 0,
    };
    if !out.status.success() {
        return 0;
    }
    parse_current_desktop_output(&String::from_utf8_lossy(&out.stdout)).unwrap_or(0)
}

/// Switch to virtual desktop `n` (1-based). Returns call success.
pub fn set_current_desktop(n: i32) -> bool {
    let n_s = n.to_string();
    matches!(
        std::process::Command::new("busctl")
            .args([
                "--user",
                "call",
                "org.kde.KWin",
                "/KWin",
                "org.kde.KWin",
                "setCurrentDesktop",
                "i",
                &n_s,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status(),
        Ok(s) if s.success()
    )
}

/// Press KWin's `Window to Desktop N` shortcut for the *active* window
/// via kglobalaccel (experimental route — there is no direct
/// move-window method on `org.kde.KWin`). Checks the shortcut is still
/// registered first; returns whether the invoke call succeeded.
pub fn invoke_window_to_desktop(n: i32) -> bool {
    let name = format!("Window to Desktop {n}");
    let names = match std::process::Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "call",
            "org.kde.kglobalaccel",
            "/component/kwin",
            "org.kde.kglobalaccel.Component",
            "shortcutNames",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => return false,
    };
    if !names.contains(&format!("\"{name}\"")) {
        eprintln!("neoscope: shortcut {name:?} not registered, skipping desktop move");
        return false;
    }
    matches!(
        std::process::Command::new("busctl")
            .args([
                "--user",
                "call",
                "org.kde.kglobalaccel",
                "/component/kwin",
                "org.kde.kglobalaccel.Component",
                "invokeShortcut",
                "s",
                &name,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status(),
        Ok(s) if s.success()
    )
}

/// Parse WindowsRunner match entries into deduplicated [`WindowInfo`] values.
///
/// Entries are `[id, title, app, relevance, score, {subtext: {data}}]`.
/// Virtual desktops, Neoscope's own overlay and duplicate ids are dropped;
/// for duplicate ids the highest-score entry wins.
pub(crate) fn parse_window_entries(entries: &[Value]) -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut scores: Vec<f64> = Vec::new();
    for entry in entries {
        let Some(arr) = entry.as_array() else {
            continue;
        };
        let id = arr
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if id.is_empty() || id.starts_with("8_") {
            continue;
        }
        let mut title = arr
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let mut app = arr
            .get(2)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        // WindowsRunner sometimes leaves the app/class field empty; fall
        // back to the `"Title - App"` suffix (same split the window plugin
        // uses) and drop the suffix from the displayed title then.
        if app.is_empty() && !title.is_empty() {
            if let Some((left, right)) = title.rsplit_once(" - ") {
                let suffix = right.trim();
                let head = left.trim();
                if !suffix.is_empty() && !head.is_empty() {
                    app = suffix.to_string();
                    title = head.to_string();
                }
            }
        }
        if title.is_empty() || app.is_empty() {
            continue;
        }
        let subtext = arr
            .get(5)
            .and_then(Value::as_object)
            .and_then(|p| p.get("subtext"))
            .and_then(Value::as_object)
            .and_then(|o| o.get("data"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if subtext.to_lowercase().starts_with("switch to desktop") {
            continue;
        }
        let app_l = app.to_lowercase();
        if app_l == "neoscope"
            || app_l == "neoscope-gui"
            || title.to_lowercase().contains("neoscope-gui")
        {
            continue;
        }
        let score = arr.get(4).and_then(Value::as_f64).unwrap_or(0.0);
        if let Some(&pos) = index.get(&id) {
            if score > scores[pos] {
                out[pos].title = title;
                out[pos].app = app;
                scores[pos] = score;
            }
            continue;
        }
        index.insert(id.clone(), out.len());
        out.push(WindowInfo { id, title, app });
        scores.push(score);
    }
    out
}

/// Ask KWin to focus the window with `id`. Returns whether the D-Bus call
/// succeeded (the window itself may still have vanished in the meantime).
pub fn focus_window_by_id(id: &str) -> bool {
    let id = id.trim();
    if id.is_empty() {
        return false;
    }
    let status = std::process::Command::new("busctl")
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
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    matches!(status, Ok(s) if s.success())
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use serde_json::json;

    fn app(name: &str, exec_tokens: &[&str]) -> DesktopEntry {
        let tokens: Vec<String> = exec_tokens.iter().map(|s| (*s).to_string()).collect();
        DesktopEntry {
            id: String::new(),
            name: name.to_string(),
            name_lower: name.to_lowercase(),
            exec: tokens.join(" "),
            exec_lower: tokens.join(" ").to_lowercase(),
            exec_tokens: tokens,
            icon: String::new(),
            terminal: false,
        }
    }

    fn entry(id: &str, title: &str, app_name: &str, score: f64) -> Value {
        json!([id, title, app_name, 100, score, {"subtext": {"type": "s", "data": "Activate running window"}}])
    }

    #[test]
    fn parse_window_entries_dedupes_and_filters() {
        let entries = vec![
            entry("0_a", "Old Title", "Alacritty", 0.5),
            entry("0_a", "New Title", "Alacritty", 0.8),
            entry("8_desktop", "A", "user-desktop", 1.0),
            entry("0_self", "neoscope-gui", "neoscope-gui", 1.0),
        ];
        let windows = parse_window_entries(&entries);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].id, "0_a");
        assert_eq!(windows[0].title, "New Title");
        assert_eq!(windows[0].app, "Alacritty");
    }

    #[test]
    fn desktop_count_counts_unique_desktop_entries_only() {
        let entries = vec![
            entry("8_a", "D", "", 0.1),
            entry("8_b", "N", "", 0.1),
            entry("8_b", "N", "", 0.1),
            entry("0_win", "Term", "kitty", 0.9),
        ];
        assert_eq!(desktop_count_from_entries(&entries), 2);
        assert_eq!(desktop_count_from_entries(&[]), 0);
    }

    #[test]
    fn parse_current_desktop_output_reads_last_token() {
        assert_eq!(parse_current_desktop_output("i 2\n"), Some(2));
        assert_eq!(parse_current_desktop_output(""), None);
        assert_eq!(parse_current_desktop_output("garbage"), None);
    }

    #[test]
    fn parse_window_entries_falls_back_to_title_suffix_when_app_is_empty() {
        let entries = vec![
            entry("0_brave", "YouTube - Brave Origin", "", 0.8),
            entry("0_plain", "Orphan Window", "", 0.5),
        ];
        let windows = parse_window_entries(&entries);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].app, "Brave Origin");
        assert_eq!(windows[0].title, "YouTube");
    }

    #[test]
    fn match_window_prefers_name_over_exec_and_is_case_insensitive() {
        let windows = vec![
            WindowInfo {
                id: "w1".into(),
                title: "VS Code - project".into(),
                app: "Code".into(),
            },
            WindowInfo {
                id: "w2".into(),
                title: "Google Chrome".into(),
                app: "Google-chrome".into(),
            },
        ];
        let code = app("Visual Studio Code", &["code", "%F"]);
        assert_eq!(
            match_window(&windows, &code).map(|w| w.id.as_str()),
            Some("w1")
        );
        let chrome = app("Google Chrome", &["google-chrome-stable", "%U"]);
        assert_eq!(
            match_window(&windows, &chrome).map(|w| w.id.as_str()),
            Some("w2")
        );
        let unknown = app("Firefox", &["firefox"]);
        assert!(match_window(&windows, &unknown).is_none());
    }

    #[test]
    fn match_window_handles_reverse_dns_window_classes() {
        let windows = vec![WindowInfo {
            id: "d".into(),
            title: "Home — Dolphin".into(),
            app: "org.kde.dolphin".into(),
        }];
        let mut dolphin = app("Dolphin", &["dolphin"]);
        dolphin.id = "org.kde.dolphin.desktop".into();
        assert_eq!(
            match_window(&windows, &dolphin).map(|w| w.id.as_str()),
            Some("d")
        );
        // Without the desktop id the last dot segment still resolves.
        let generic = app("Dolphin", &["dolphin"]);
        assert_eq!(
            match_window(&windows, &generic).map(|w| w.id.as_str()),
            Some("d")
        );
    }

    #[test]
    fn match_window_picks_top_ranked_of_multiple_windows() {
        let windows = vec![
            WindowInfo {
                id: "low".into(),
                title: "Alacritty".into(),
                app: "Alacritty".into(),
            },
            WindowInfo {
                id: "high".into(),
                title: "Alacritty — build".into(),
                app: "Alacritty".into(),
            },
        ];
        let alacritty = app("Alacritty", &["alacritty"]);
        // Ties keep snapshot order; both windows match the same app key.
        assert_eq!(
            match_window(&windows, &alacritty).map(|w| w.id.as_str()),
            Some("low")
        );
    }
}
