use std::collections::BTreeSet;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use neoscope_core::config::{load_user_map, save_user_map, Config};
use neoscope_core::ipc;
use neoscope_core::palette::{self, Palette};
use neoscope_core::paths;
use serde_json::json;

struct GuiState {
    config: Config,
    schemes: std::collections::BTreeMap<String, Palette>,
    system_palette: Palette,
    preview_palette: Option<Palette>,
    kdeglobals_mtime: Option<SystemTime>,
    /// Mtime of `config.json` when `config`/`schemes`/`plugins` were loaded.
    config_mtime: Option<SystemTime>,
    /// Discovered plugins, cached alongside the config they were found with.
    plugins: Vec<neoscope_core::plugins::DiscoveredPlugin>,
    /// Bumped whenever config/plugins are reloaded so the GUI can clear caches.
    config_generation: u64,
}

fn config_mtime() -> Option<SystemTime> {
    std::fs::metadata(paths::config_path())
        .and_then(|m| m.modified())
        .ok()
}

impl GuiState {
    /// Reload config + theme registry + plugin discovery only when the
    /// config file changed since they were loaded (stat-only otherwise).
    /// This replaces per-call reloads on hot paths (per-keystroke
    /// command-mode lookups, palette polls) while still picking up
    /// external config writes (theme plugin, hand edits) promptly.
    fn refresh_config_if_changed(&mut self) {
        let mtime = config_mtime();
        if mtime != self.config_mtime {
            self.config_mtime = mtime;
            self.config = Config::load();
            self.plugins = neoscope_core::plugins::discover_plugins(&self.config);
            self.schemes = palette::load_theme_registry_with_plugins(&self.config, &self.plugins);
            self.preview_palette = None;
            self.config_generation = self.config_generation.wrapping_add(1);
        }
    }
}

fn load_state() -> GuiState {
    let config = Config::load();
    let plugins = neoscope_core::plugins::discover_plugins(&config);
    let schemes = palette::load_theme_registry_with_plugins(&config, &plugins);
    let system_palette = palette::read_kde_palette(&paths::kdeglobals_path());
    let kdeglobals_mtime = std::fs::metadata(paths::kdeglobals_path())
        .and_then(|m| m.modified())
        .ok();
    GuiState {
        config,
        schemes,
        system_palette,
        preview_palette: None,
        kdeglobals_mtime,
        config_mtime: config_mtime(),
        plugins,
        config_generation: 0,
    }
}

fn state() -> &'static Mutex<GuiState> {
    static STATE: OnceLock<Mutex<GuiState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(load_state()))
}

fn palette_to_json(p: &Palette) -> String {
    json!({
        "name": p.name,
        "bg": p.bg,
        "surface": p.surface,
        "fg": p.fg,
        "muted": p.muted,
        "accent": p.accent,
        "border": p.border,
    })
    .to_string()
}

fn cstring(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

#[no_mangle]
pub extern "C" fn neoscope_gui_palette_json() -> *mut c_char {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring(palette_to_json(&palette::default_palette())),
    };
    // Refresh config/registry only when the config file changed, so
    // external config writes (theme plugin) are visible without GUI
    // restart but polls don't reread everything every call.
    st.refresh_config_if_changed();
    let p = st
        .preview_palette
        .clone()
        .unwrap_or_else(|| palette::effective_palette(&st.config, &st.schemes, &st.system_palette));
    cstring(palette_to_json(&p))
}

#[no_mangle]
pub extern "C" fn neoscope_gui_colorscheme_live_preview() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return true,
    };
    st.refresh_config_if_changed();
    st.config.colorscheme_live_preview
}

#[no_mangle]
pub extern "C" fn neoscope_gui_preview_colorscheme(name: *const c_char) -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    if name.is_null() {
        st.preview_palette = None;
        return true;
    }
    let name = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(s) => s.trim(),
        Err(_) => return false,
    };
    if name.is_empty() {
        st.preview_palette = None;
        return true;
    }
    let key = name.to_lowercase();
    let pal = if key == "auto" {
        Some(st.system_palette.clone())
    } else {
        st.schemes.get(&key).cloned()
    };
    match pal {
        Some(p) => {
            st.preview_palette = Some(p);
            true
        }
        None => {
            st.preview_palette = None;
            false
        }
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_clear_theme_preview() -> bool {
    if let Ok(mut st) = state().lock() {
        let had_preview = st.preview_palette.is_some();
        st.preview_palette = None;
        had_preview
    } else {
        false
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search_position() -> *mut c_char {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring("center".to_string()),
    };
    st.refresh_config_if_changed();
    cstring(st.config.search_position.as_str().to_string())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search_position_cycle_down() -> *mut c_char {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring("Ctrl+J".to_string()),
    };
    st.refresh_config_if_changed();
    cstring(st.config.search_position_cycle_down.clone())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search_position_cycle_up() -> *mut c_char {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring("Ctrl+K".to_string()),
    };
    st.refresh_config_if_changed();
    cstring(st.config.search_position_cycle_up.clone())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_animate_search_position() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    st.config.animate_search_position
}

/// Persist the live-toggled position (called once when a query is
/// submitted, never per keypress). Writes only `searchPosition` through
/// the atomic user-map save and updates the cached config in place.
#[no_mangle]
pub extern "C" fn neoscope_gui_persist_search_position(pos: *const c_char) -> bool {
    if pos.is_null() {
        return false;
    }
    let pos_str = match unsafe { CStr::from_ptr(pos) }.to_str() {
        Ok(s) => s.trim().to_string(),
        Err(_) => return false,
    };
    if !matches!(pos_str.as_str(), "top" | "center" | "bottom") {
        return false;
    }
    let path = paths::config_path();
    let mut map = match load_user_map(&path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("warning: cannot persist searchPosition: {e}");
            return false;
        }
    };
    map.insert(
        "searchPosition".to_string(),
        serde_json::Value::String(pos_str.clone()),
    );
    if let Err(e) = save_user_map(&path, &map) {
        eprintln!("warning: cannot persist searchPosition: {e}");
        return false;
    }
    if let Ok(mut st) = state().lock() {
        st.config.search_position = neoscope_core::config::SearchPosition::parse(&pos_str);
        st.config_mtime = config_mtime();
    }
    true
}

#[no_mangle]
pub extern "C" fn neoscope_gui_max_visible_rows() -> i32 {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return 6,
    };
    st.refresh_config_if_changed();
    st.config.max_visible_rows.unwrap_or(6) as i32
}

#[no_mangle]
pub extern "C" fn neoscope_gui_animate_search() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    st.config.animate_search
}

#[no_mangle]
pub extern "C" fn neoscope_gui_hide_cursor_on_show() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    st.config.hide_cursor_on_show
}

#[no_mangle]
pub extern "C" fn neoscope_gui_suicide_on_idle() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    st.config.suicide_on_idle
}

#[no_mangle]
pub extern "C" fn neoscope_gui_respawn_timeout_ms() -> i32 {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return 30_000,
    };
    st.refresh_config_if_changed();
    st.config.respawn_timeout_ms.clamp(1000, i32::MAX as i64) as i32
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search_debounce_ms() -> i32 {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return 180,
    };
    st.refresh_config_if_changed();
    st.config.search_debounce_ms.clamp(0, 10_000) as i32
}

#[no_mangle]
pub extern "C" fn neoscope_gui_cycle_colorscheme(delta: i32) -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    let names: Vec<String> = st.schemes.keys().cloned().collect();
    let Some(next) = palette::cycle_colorscheme(&names, &st.config.colorscheme, delta as i64)
    else {
        return false;
    };
    st.config.colorscheme = next.clone();

    // BUG-04 safe save: mutate only user map keys.
    let path = paths::config_path();
    let mut map = match load_user_map(&path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("neoscope-gui: failed to load config for save: {e}");
            return true;
        }
    };
    map.insert("colorscheme".to_string(), json!(next));
    if let Err(e) = save_user_map(&path, &map) {
        eprintln!("neoscope-gui: failed to save config: {e}");
    } else {
        // Cached config already reflects this write; adopt its mtime so
        // the next refresh doesn't immediately reload it.
        st.config_mtime = config_mtime();
    }
    true
}

#[no_mangle]
pub extern "C" fn neoscope_gui_config_generation() -> u64 {
    match state().lock() {
        Ok(mut st) => {
            st.refresh_config_if_changed();
            st.config_generation
        }
        Err(_) => 0,
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_poll_kdeglobals() -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    st.refresh_config_if_changed();
    let mtime = std::fs::metadata(paths::kdeglobals_path())
        .and_then(|m| m.modified())
        .ok();
    if mtime != st.kdeglobals_mtime {
        st.kdeglobals_mtime = mtime;
        st.system_palette = palette::read_kde_palette(&paths::kdeglobals_path());
        // Only signal visible change when following system.
        return st.config.is_auto_colorscheme();
    }
    false
}

#[no_mangle]
pub extern "C" fn neoscope_gui_daemon_state_json() -> *mut c_char {
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"state"}),
    );
    let json = match resp {
        Ok(v) => v.to_string(),
        Err(_) => "{}".to_string(),
    };
    cstring(json)
}

#[no_mangle]
pub extern "C" fn neoscope_gui_wait_daemon_state_json(since_seq: i64) -> *mut c_char {
    let req = if since_seq < 0 {
        json!({"cmd": "state"})
    } else {
        json!({"cmd": "wait_state", "since": since_seq as u64, "timeoutMs": 5000})
    };
    let resp = ipc::send_request(&neoscope_core::paths::socket_path(), &req);
    let json = match resp {
        Ok(v) => v.to_string(),
        Err(_) => "{}".to_string(),
    };
    cstring(json)
}

fn split_after_case_insensitive_prefix<'a>(
    original: &'a str,
    lower_prefix: &str,
) -> Option<&'a str> {
    let mut consumed_lower = 0usize;
    for (idx, ch) in original.char_indices() {
        if consumed_lower == lower_prefix.len() {
            return Some(&original[idx..]);
        }
        let mut buf = [0u8; 4];
        for lc in ch.to_lowercase() {
            let s = lc.encode_utf8(&mut buf);
            consumed_lower += s.len();
            if consumed_lower > lower_prefix.len() {
                return None;
            }
        }
        if consumed_lower == lower_prefix.len() {
            return Some(&original[idx + ch.len_utf8()..]);
        }
    }
    if consumed_lower == lower_prefix.len() {
        Some("")
    } else {
        None
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_command_mode_json(query: *const c_char) -> *mut c_char {
    let query = unsafe {
        if query.is_null() {
            ""
        } else {
            CStr::from_ptr(query).to_str().unwrap_or("")
        }
    };
    // Hot path (per keystroke): use cached plugin discovery, refreshed
    // only when the config file changed — never rediscover per call.
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring(json!({"active": false}).to_string()),
    };
    st.refresh_config_if_changed();
    let trimmed = query.trim_start();
    let lower = trimmed.to_lowercase();
    for p in &st.plugins {
        for prefix in &p.manifest.command_prefixes {
            let lp = prefix.to_lowercase();
            let is_exact = lower == lp;
            let is_delim_prefix = lp.ends_with(' ');
            let is_arg_prefix = if is_delim_prefix {
                lower.starts_with(&lp)
            } else {
                lower.starts_with(&lp) && matches!(lower.as_bytes().get(lp.len()), Some(b' '))
            };
            if is_exact || is_arg_prefix {
                let (stored_prefix, remainder) = if is_exact {
                    let normalized = if is_delim_prefix || prefix.ends_with(':') {
                        prefix.clone()
                    } else {
                        format!("{prefix} ")
                    };
                    (normalized, String::new())
                } else if is_delim_prefix {
                    (
                        prefix.clone(),
                        split_after_case_insensitive_prefix(trimmed, &lp)
                            .unwrap_or("")
                            .to_string(),
                    )
                } else {
                    let rest = split_after_case_insensitive_prefix(trimmed, &lp).unwrap_or("");
                    let delim = rest.chars().next().unwrap_or(' ');
                    let after_delim = rest.strip_prefix(delim).unwrap_or(rest);
                    (format!("{prefix}{delim}"), after_delim.to_string())
                };
                let icon = if !p.manifest.search_bar_icon.is_empty() {
                    p.manifest.search_bar_icon.clone()
                } else {
                    p.manifest.icon.clone()
                };
                return cstring(
                    json!({
                        "active": true,
                        "prefix": stored_prefix,
                        "icon": icon,
                        "placeholder": p.manifest.command_placeholder,
                        "remainder": remainder,
                    })
                    .to_string(),
                );
            }
        }
    }
    cstring(json!({"active": false}).to_string())
}

fn search_to_json(query: *const c_char, apps_only: bool) -> String {
    let query = unsafe {
        if query.is_null() {
            ""
        } else {
            CStr::from_ptr(query).to_str().unwrap_or("")
        }
    };
    let mut cmd = json!({"cmd":"search","query": query});
    if apps_only {
        cmd["appsOnly"] = json!(true);
    }
    let resp = ipc::send_request(&neoscope_core::paths::socket_path(), &cmd);
    match resp {
        Ok(v) => v
            .get("results")
            .cloned()
            .unwrap_or_else(|| json!([]))
            .to_string(),
        Err(_) => "[]".to_string(),
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search(query: *const c_char) -> *mut c_char {
    let json = search_to_json(query, false);
    CString::new(json)
        .unwrap_or_else(|_| CString::new("[]").unwrap())
        .into_raw()
}

/// Streaming search (T9): invokes `callback(userdata, line)` for each
/// reply line as it arrives (apps chunk, per-plugin chunks, final) and
/// returns the final line as a `results` JSON array string.
#[no_mangle]
pub extern "C" fn neoscope_gui_search_stream(
    query: *const c_char,
    callback: Option<extern "C" fn(*mut std::ffi::c_void, *const c_char)>,
    userdata: *mut std::ffi::c_void,
) -> *mut c_char {
    let query = unsafe {
        if query.is_null() {
            ""
        } else {
            CStr::from_ptr(query).to_str().unwrap_or("")
        }
    };
    let mut on_line = |line: &str| {
        if let Some(cb) = callback {
            if let Ok(cs) = CString::new(line) {
                cb(userdata, cs.as_ptr());
            }
        }
    };
    let resp = ipc::send_request_streaming(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"search","query": query, "stream": true}),
        &mut on_line,
    );
    let json = match resp {
        Ok(last) => serde_json::from_str::<serde_json::Value>(&last)
            .ok()
            .and_then(|v| v.get("results").cloned())
            .map(|r| r.to_string())
            .unwrap_or_else(|| "[]".to_string()),
        Err(_) => "[]".to_string(),
    };
    CString::new(json)
        .unwrap_or_else(|_| CString::new("[]").unwrap())
        .into_raw()
}

#[no_mangle]
pub extern "C" fn neoscope_gui_search_apps_only(query: *const c_char) -> *mut c_char {
    let json = search_to_json(query, true);
    CString::new(json)
        .unwrap_or_else(|_| CString::new("[]").unwrap())
        .into_raw()
}

/// Send a visibility command (`toggle`/`open`/`hide`) to the daemon.
/// Used by duplicate GUI launches (argv) instead of spawning a second
/// window; the running instance follows daemon state as usual.
#[no_mangle]
pub extern "C" fn neoscope_gui_send_daemon_cmd(cmd: *const c_char) -> bool {
    let cmd = unsafe {
        if cmd.is_null() {
            return false;
        }
        match CStr::from_ptr(cmd).to_str() {
            Ok(s) => s,
            Err(_) => return false,
        }
    };
    let resp = ipc::send_request(&neoscope_core::paths::socket_path(), &json!({"cmd": cmd}));
    matches!(resp, Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true))
}

#[no_mangle]
pub extern "C" fn neoscope_gui_hide() -> bool {
    let resp = ipc::send_request(&neoscope_core::paths::socket_path(), &json!({"cmd":"hide"}));
    matches!(resp, Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true))
}

#[no_mangle]
pub extern "C" fn neoscope_gui_launch(
    exec: *const c_char,
    terminal: bool,
    window_id: *const c_char,
    secondary: bool,
) -> *mut c_char {
    let exec = unsafe {
        if exec.is_null() {
            return cstring(json!({"ok": false, "error": "missing exec"}).to_string());
        }
        match CStr::from_ptr(exec).to_str() {
            Ok(s) => s,
            Err(_) => {
                return cstring(json!({"ok": false, "error": "invalid exec utf-8"}).to_string())
            }
        }
    };
    let window_id = unsafe {
        if window_id.is_null() {
            String::new()
        } else {
            CStr::from_ptr(window_id).to_str().unwrap_or("").to_string()
        }
    };
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"launch","exec": exec, "terminal": terminal, "windowId": window_id, "secondary": secondary}),
    )
    .unwrap_or_else(|e| json!({"ok": false, "error": e}));
    cstring(resp.to_string())
}

fn window_signatures() -> Vec<String> {
    let mut sigs = neoscope_core::apps::window_wait_signatures();
    sigs.sort();
    sigs
}

#[no_mangle]
pub extern "C" fn neoscope_gui_window_signature_json() -> *mut c_char {
    cstring(json!(window_signatures()).to_string())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_wait_for_window_change(
    baseline_json: *const c_char,
    timeout_ms: i32,
) -> bool {
    let baseline: BTreeSet<String> = unsafe {
        if baseline_json.is_null() {
            BTreeSet::new()
        } else {
            CStr::from_ptr(baseline_json)
                .to_str()
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                .map(|v| v.into_iter().collect())
                .unwrap_or_default()
        }
    };
    let timeout = Duration::from_millis(timeout_ms.clamp(0, 60_000) as u64);
    let start = Instant::now();
    loop {
        let current: BTreeSet<String> = window_signatures().into_iter().collect();
        if current != baseline {
            return true;
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return false;
        }
        let remaining = timeout.saturating_sub(elapsed);
        std::thread::sleep(remaining.min(Duration::from_millis(200)));
    }
}

#[no_mangle]
pub extern "C" fn neoscope_gui_activate(
    plugin: *const c_char,
    payload_json: *const c_char,
    secondary: bool,
) -> *mut c_char {
    let plugin = unsafe {
        if plugin.is_null() {
            return cstring(json!({"ok":false,"error":"missing plugin"}).to_string());
        }
        match CStr::from_ptr(plugin).to_str() {
            Ok(s) => s,
            Err(_) => {
                return cstring(json!({"ok":false,"error":"invalid plugin utf-8"}).to_string());
            }
        }
    };
    let payload: serde_json::Value = unsafe {
        if payload_json.is_null() {
            json!({})
        } else {
            match CStr::from_ptr(payload_json).to_str() {
                Ok(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                Err(_) => json!({}),
            }
        }
    };
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"activate","plugin": plugin, "payload": payload, "secondary": secondary}),
    )
    .unwrap_or_else(|e| json!({"ok":false,"error":e}));
    cstring(resp.to_string())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_action(
    plugin: *const c_char,
    action: *const c_char,
    payload_json: *const c_char,
) -> bool {
    let plugin = unsafe {
        if plugin.is_null() {
            return false;
        }
        match CStr::from_ptr(plugin).to_str() {
            Ok(s) => s,
            Err(_) => return false,
        }
    };
    let action = unsafe {
        if action.is_null() {
            return false;
        }
        match CStr::from_ptr(action).to_str() {
            Ok(s) => s,
            Err(_) => return false,
        }
    };
    let payload: serde_json::Value = unsafe {
        if payload_json.is_null() {
            json!({})
        } else {
            match CStr::from_ptr(payload_json).to_str() {
                Ok(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                Err(_) => json!({}),
            }
        }
    };
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"action","plugin": plugin, "action": action, "payload": payload}),
    );
    matches!(resp, Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true))
}

#[no_mangle]
pub extern "C" fn neoscope_gui_ui_slot_json(
    plugin: *const c_char,
    slot: *const c_char,
) -> *mut c_char {
    let plugin = unsafe {
        if plugin.is_null() {
            ""
        } else {
            CStr::from_ptr(plugin).to_str().unwrap_or("")
        }
    };
    let slot = unsafe {
        if slot.is_null() {
            ""
        } else {
            CStr::from_ptr(slot).to_str().unwrap_or("")
        }
    };
    if plugin.is_empty() || slot.is_empty() {
        return cstring("{}".to_string());
    }
    // Cached discovery (refreshed on config change), not per-call.
    let source = {
        let mut st = match state().lock() {
            Ok(s) => s,
            Err(_) => return cstring("{}".to_string()),
        };
        st.refresh_config_if_changed();
        let Some(p) = st.plugins.iter().find(|p| p.manifest.id == plugin) else {
            return cstring("{}".to_string());
        };
        let rel = p
            .manifest
            .raw
            .get("uiSlots")
            .and_then(|v| v.as_object())
            .and_then(|m| m.get(slot))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if rel.is_empty() {
            return cstring("{}".to_string());
        }
        let path = p.dir.join(rel);
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_file() {
            return cstring("{}".to_string());
        }
        format!("file://{}", path.to_string_lossy())
    };
    cstring(
        json!({
            "plugin": plugin,
            "slot": slot,
            "source": source,
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn neoscope_gui_global_ui_slot_json(slot: *const c_char) -> *mut c_char {
    let slot = unsafe {
        if slot.is_null() {
            ""
        } else {
            CStr::from_ptr(slot).to_str().unwrap_or("").trim()
        }
    };
    if slot.is_empty() {
        return cstring("{}".to_string());
    }
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring("{}".to_string()),
    };
    st.refresh_config_if_changed();
    let candidates = neoscope_core::plugins::global_ui_slot_candidates(&st.plugins, slot);
    for (plugin, rel) in candidates {
        let path = plugin.dir.join(rel);
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_file() {
            continue;
        }
        let source = format!("file://{}", path.to_string_lossy());
        return cstring(
            json!({
                "plugin": plugin.manifest.id,
                "slot": slot,
                "source": source,
            })
            .to_string(),
        );
    }
    cstring("{}".to_string())
}

#[no_mangle]
pub extern "C" fn neoscope_gui_keybinding_action(
    plugin: *const c_char,
    combo: *const c_char,
) -> *mut c_char {
    let plugin = unsafe {
        if plugin.is_null() {
            ""
        } else {
            CStr::from_ptr(plugin).to_str().unwrap_or("")
        }
    };
    let combo = unsafe {
        if combo.is_null() {
            ""
        } else {
            CStr::from_ptr(combo).to_str().unwrap_or("")
        }
    }
    .trim()
    .to_string();
    if plugin.is_empty() || combo.is_empty() {
        return cstring(String::new());
    }
    // Cached discovery (refreshed on config change), not per keypress.
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return cstring(String::new()),
    };
    st.refresh_config_if_changed();
    let Some(p) = st.plugins.iter().find(|p| p.manifest.id == plugin) else {
        return cstring(String::new());
    };
    let action = p
        .manifest
        .raw
        .get("keybindings")
        .and_then(|v| v.as_object())
        .and_then(|m| {
            m.iter().find_map(|(k, v)| {
                let s = v.as_str()?.trim();
                if s.eq_ignore_ascii_case(&combo) {
                    Some(k.clone())
                } else {
                    None
                }
            })
        })
        .unwrap_or_default();
    cstring(action)
}

#[no_mangle]
pub extern "C" fn neoscope_gui_free_string(s: *mut c_char) {
    if s.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(s));
    }
}
