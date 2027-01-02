//! Plugin session lifecycle and unlocked concurrent search/activate/action handlers.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::{lock_state, DaemonState, PluginGate, MAX_PLUGIN_RESTARTS};
use crate::apps;
use crate::plugin_host::{self, PluginProcess};

/// One candidate plugin run for a full search. The process itself is only
/// claimed (from the session, or spawned) by the worker thread after it
/// acquires the plugin's gate, so a newer search can supersede this one
/// while it is still waiting (T1).
struct PluginSearchJob {
    plugin_id: String,
    plugin_dir: PathBuf,
    exec: String,
    section: Value,
    options: Value,
    prefixes: Vec<String>,
    matched_prefix: Option<String>,
    remainder: Option<String>,
    is_no_results: bool,
    launch_defaults: Value,
    gate: Arc<PluginGate>,
    search_token: u64,
}

enum PluginSearchOutcome {
    /// A newer search superseded this one before it acquired the plugin;
    /// the gate was never claimed, so it must not be released.
    Superseded,
    /// Restart limit already reached; gate claimed, released by merger.
    RestartLimit(String),
    /// Spawn/init failed; gate claimed, released by merger.
    SpawnFailed(String),
    /// Search ran on `proc`; gate claimed, released by merger.
    Searched(PluginProcess, Result<Value, String>),
}

fn prepare_plugin_exec(
    st: &DaemonState,
    plugin_id: &str,
) -> Result<(PathBuf, String, Value, Value), Value> {
    if plugin_id.trim().is_empty() {
        return Err(json!({"ok": false, "error": "missing plugin"}));
    }
    let Some(plugin) = st.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
        return Err(json!({"ok": false, "error": format!("unknown plugin: {plugin_id}")}));
    };
    let Some(exec) = plugin.manifest.exec.clone() else {
        return Err(
            json!({"ok": false, "error": format!("plugin '{}' has no exec", plugin.manifest.id)}),
        );
    };
    let section = st
        .config
        .plugins
        .get(&plugin.manifest.id)
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    let options = crate::plugins::effective_plugin_options(
        &plugin.manifest.id,
        plugin.manifest.raw.get("options"),
        Some(&section),
    );
    Ok((plugin.dir.clone(), exec, section, options))
}

struct PreparedSearch {
    apps_results: Vec<Value>,
    jobs: Vec<PluginSearchJob>,
    reload_gen: u64,
    plugins_start: std::time::Instant,
    timing_start: std::time::Instant,
    query: String,
    command_mode: bool,
}

enum SearchPrep {
    Immediate(Value, bool, u64),
    Full(PreparedSearch),
}

/// Build the result row for a desktop app. When a live window matches
/// (`active`), the row gets an `Active` badge, the window title as its
/// subtitle (what Enter will focus) and the window id in its payload.
fn app_result_row(app: &apps::DesktopEntry, active: Option<&apps::WindowInfo>) -> Value {
    let subtitle = active
        .map(|win| win.title.clone())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| app.exec.clone());
    let mut item = json!({
        "kind": "app",
        "plugin": "",
        "title": app.name,
        "subtitle": subtitle,
        "icon": app.icon,
        "searchBarIcon": "",
        "uiSlot": "",
        "launch": {"completion": "window"},
        "payload": {"exec": app.exec, "terminal": app.terminal}
    });
    if let Some(win) = active {
        item["payload"]["windowId"] = json!(win.id);
        item["badges"] = json!(["Active"]);
        item["ui"] = json!({"row": {"badgeTone": "success"}});
    }
    item
}

/// Merge manifest-level `launch` defaults into plugin result rows without
/// overwriting row-level overrides (row fields win per key).
fn apply_launch_defaults(items: &mut [Value], defaults: &Value) {
    let Some(default_obj) = defaults.as_object() else {
        return;
    };
    if default_obj.is_empty() {
        return;
    }
    for item in items {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        let mut merged = default_obj.clone();
        if let Some(Value::Object(row)) = obj.get("launch") {
            for (key, value) in row {
                merged.insert(key.clone(), value.clone());
            }
        }
        obj.insert("launch".to_string(), Value::Object(merged));
    }
}

fn prepare_search(state: &Mutex<DaemonState>, msg: &Value) -> SearchPrep {
    let timing_start = std::time::Instant::now();
    let query = msg.get("query").and_then(Value::as_str).unwrap_or("");
    let apps_only = msg.get("appsOnly").and_then(Value::as_bool) == Some(true);
    let slash_only = query.trim() == "/";
    let mut st = lock_state(state);
    st.flush_if_expired();
    let command_match = st.runtime_registry.match_command(query);
    let command_mode = command_match.is_some();
    let limit = msg
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(st.config.max_results as usize);
    let results: Vec<Value> = if command_mode || slash_only {
        Vec::new()
    } else {
        let focus_existing = st.config.focus_existing_window;
        let window_snapshot = st.window_snapshot.clone();
        apps::search_apps(&st.apps, query, limit)
            .into_iter()
            .map(|app| {
                let active = focus_existing
                    .then(|| apps::match_window_loose(&window_snapshot, &app))
                    .flatten();
                app_result_row(&app, active)
            })
            .collect()
    };

    if query.trim().is_empty() || slash_only {
        crate::timing::log_line(format!(
            "daemon search empty total={:.2}ms results={}",
            timing_start.elapsed().as_secs_f64() * 1000.0,
            results.len()
        ));
        return SearchPrep::Immediate(
            json!({"ok": true, "results": results}),
            st.visible,
            st.version,
        );
    }

    if apps_only {
        crate::timing::log_line(format!(
            "daemon search apps-only total={:.2}ms results={}",
            timing_start.elapsed().as_secs_f64() * 1000.0,
            results.len()
        ));
        return SearchPrep::Immediate(
            json!({"ok": true, "results": results}),
            st.visible,
            st.version,
        );
    }

    let plugins_start = std::time::Instant::now();
    let app_count = results.len();
    let plugin_order: Vec<usize> = match &command_match {
        Some(cm) => cm.plugin_indices.clone(),
        None => crate::plugins::order_for_normal_search(&st.plugins),
    };
    let matched_prefix = command_match.as_ref().map(|m| m.prefix.clone());
    let remainder = command_match.as_ref().map(|m| m.remainder.clone());

    let mut jobs: Vec<PluginSearchJob> = Vec::new();
    for idx in plugin_order {
        let (
            plugin_id,
            plugin_dir,
            exec,
            section,
            options,
            prefixes,
            is_no_results,
            launch_defaults,
        ) = {
            let plugin = &st.plugins[idx];
            let prefixes = st.runtime_registry.prefixes_for(idx).to_vec();
            let is_no_results = plugin.manifest.show_when == "no_results";
            if is_no_results && app_count > 0 {
                continue;
            }
            let Some(exec) = plugin.manifest.exec.clone() else {
                continue;
            };
            let launch_defaults = plugin
                .manifest
                .raw
                .get("launch")
                .filter(|v| v.is_object())
                .cloned()
                .unwrap_or_else(|| json!({}));
            let section = st
                .config
                .plugins
                .get(&plugin.manifest.id)
                .cloned()
                .unwrap_or_else(|| Value::Object(Default::default()));
            let options = crate::plugins::effective_plugin_options(
                &plugin.manifest.id,
                plugin.manifest.raw.get("options"),
                Some(&section),
            );
            (
                plugin.manifest.id.clone(),
                plugin.dir.clone(),
                exec,
                section,
                options,
                prefixes,
                is_no_results,
                launch_defaults,
            )
        };

        // Registering supersedes any earlier search still waiting for
        // this plugin (T1). Apps-only/empty searches return above and
        // never reach here, so they don't bump the token. No process
        // is claimed or spawned under the global lock: the worker
        // claims the gate first, then takes/spawns the process.
        let gate = st
            .plugin_sessions
            .entry(plugin_id.clone())
            .or_default()
            .gate
            .clone();
        let search_token = gate.register_search();
        jobs.push(PluginSearchJob {
            plugin_id,
            plugin_dir,
            exec,
            section,
            options,
            prefixes,
            matched_prefix: matched_prefix.clone(),
            remainder: remainder.clone(),
            is_no_results,
            launch_defaults,
            gate,
            search_token,
        });
    }
    SearchPrep::Full(PreparedSearch {
        apps_results: results,
        jobs,
        reload_gen: st.reload_generation,
        plugins_start,
        timing_start,
        query: query.to_string(),
        command_mode,
    })
}

/// Run all prepared plugin jobs concurrently. As each job finishes, its
/// session is updated and its gate released under/arm-around the global
/// lock, and `on_items` is invoked (in finish order) with the plugin's
/// items on success. Returns the full results in plugin order (apps
/// first), exactly as the legacy single-reply search assembled them.
type SearchItemsCallback<'a> = dyn FnMut(usize, &str, Option<&[Value]>) + 'a;

fn execute_plugin_search(
    state: &Mutex<DaemonState>,
    plan: PreparedSearch,
    on_items: &mut SearchItemsCallback<'_>,
) -> (Vec<Value>, bool, u64) {
    let PreparedSearch {
        apps_results,
        jobs,
        reload_gen,
        plugins_start,
        timing_start,
        query,
        command_mode,
    } = plan;
    let mut results = apps_results;

    let job_meta: Vec<(String, Arc<PluginGate>, bool, Value)> = jobs
        .iter()
        .map(|j| {
            (
                j.plugin_id.clone(),
                j.gate.clone(),
                j.is_no_results,
                j.launch_defaults.clone(),
            )
        })
        .collect();
    let job_count = jobs.len();
    let mut received = vec![false; job_count];
    let mut items_by_idx: Vec<Option<Vec<Value>>> = vec![None; job_count];
    let mut procs_to_shutdown: Vec<PluginProcess> = Vec::new();

    let (tx, rx) = std::sync::mpsc::channel::<(usize, PluginSearchOutcome)>();
    std::thread::scope(|scope| {
        let query_ref = query.as_str();
        for (idx, job) in jobs.into_iter().enumerate() {
            let tx = tx.clone();
            scope.spawn(move || {
                // Wait without holding the global lock. A superseded
                // search abandons here instead of running a stale query.
                let outcome = if !job.gate.acquire_search(job.search_token) {
                    PluginSearchOutcome::Superseded
                } else {
                    let ready = {
                        let mut st = lock_state(state);
                        st.take_ready_plugin_proc(&job.plugin_id)
                    };
                    let proc = match ready {
                        Ok(Some(proc)) => proc,
                        Ok(None) => match spawn_and_init(
                            &job.plugin_dir,
                            &job.exec,
                            &job.section,
                            &job.options,
                        ) {
                            Ok(proc) => proc,
                            Err(e) => {
                                let _ = tx.send((idx, PluginSearchOutcome::SpawnFailed(e)));
                                return;
                            }
                        },
                        Err(e) => {
                            let _ = tx.send((idx, PluginSearchOutcome::RestartLimit(e)));
                            return;
                        }
                    };
                    let mut proc = proc;
                    let result = proc.search(
                        query_ref,
                        job.section,
                        job.options,
                        &job.prefixes,
                        job.matched_prefix.as_deref(),
                        job.remainder.as_deref(),
                        plugin_host::DEFAULT_TIMEOUT,
                    );
                    PluginSearchOutcome::Searched(proc, result)
                };
                let _ = tx.send((idx, outcome));
            });
        }
        drop(tx);

        // Coordinator (this thread): handle each outcome as it finishes.
        while let Ok((idx, outcome)) = rx.recv() {
            received[idx] = true;
            let (plugin_id, gate, is_no_results, launch_defaults) = job_meta[idx].clone();
            let claimed = !matches!(outcome, PluginSearchOutcome::Superseded);
            let mut chunk_items: Option<Vec<Value>> = None;
            {
                let mut st = lock_state(state);
                let same_generation = st.reload_generation == reload_gen;
                match outcome {
                    PluginSearchOutcome::Superseded => {}
                    PluginSearchOutcome::RestartLimit(e) | PluginSearchOutcome::SpawnFailed(e) => {
                        eprintln!("warning: plugin {plugin_id} search failed: {e}");
                        if same_generation {
                            st.record_plugin_search_failure(&plugin_id);
                        }
                    }
                    PluginSearchOutcome::Searched(proc, Ok(result)) => {
                        let mut items = result
                            .get("items")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        apply_launch_defaults(&mut items, &launch_defaults);
                        if same_generation {
                            if let Some(prev) = st.finish_plugin_search_success(&plugin_id, proc) {
                                procs_to_shutdown.push(prev);
                            }
                        } else {
                            procs_to_shutdown.push(proc);
                        }
                        chunk_items = Some(items.clone());
                        items_by_idx[idx] = Some(items);
                    }
                    PluginSearchOutcome::Searched(proc, Err(e)) => {
                        eprintln!("warning: plugin {plugin_id} search failed: {e}");
                        if same_generation {
                            st.record_plugin_search_failure(&plugin_id);
                        }
                        procs_to_shutdown.push(proc);
                    }
                }
            }
            // Release only after this plugin's session state is consistent.
            if claimed {
                gate.release();
            }
            if !is_no_results {
                on_items(idx, &plugin_id, chunk_items.as_deref());
            }
        }
    });

    // Workers that panicked never sent an outcome: record and release.
    for idx in 0..job_count {
        if !received[idx] {
            let (plugin_id, gate, _, _) = &job_meta[idx];
            eprintln!("warning: plugin {plugin_id} search failed: worker thread panicked");
            {
                let mut st = lock_state(state);
                if st.reload_generation == reload_gen {
                    st.record_plugin_search_failure(plugin_id);
                }
            }
            gate.release();
        }
    }

    if !procs_to_shutdown.is_empty() {
        std::thread::spawn(move || {
            for mut proc in procs_to_shutdown {
                let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            }
        });
    }

    let mut deferred: Vec<(usize, String, Vec<Value>)> = Vec::new();
    for (idx, items) in items_by_idx.into_iter().enumerate() {
        let Some(items) = items else { continue };
        let (plugin_id, _, is_no_results, _) = &job_meta[idx];
        if *is_no_results {
            deferred.push((idx, plugin_id.clone(), items));
        } else {
            results.extend(items);
        }
    }
    if results.is_empty() && !deferred.is_empty() {
        for (idx, plugin_id, items) in deferred {
            on_items(idx, &plugin_id, Some(&items));
            results.extend(items);
        }
    }
    let (visible, version) = {
        let st = lock_state(state);
        (st.visible, st.version)
    };

    crate::timing::log_line(format!(
        "daemon search full total={:.2}ms plugins={:.2}ms results={} command_mode={}",
        timing_start.elapsed().as_secs_f64() * 1000.0,
        plugins_start.elapsed().as_secs_f64() * 1000.0,
        results.len(),
        command_mode
    ));
    (results, visible, version)
}

/// Legacy single-reply search (CLI and non-streaming GUI stages).
pub(super) fn handle_search_unlocked(
    state: &Mutex<DaemonState>,
    msg: &Value,
) -> (Value, bool, u64) {
    match prepare_search(state, msg) {
        SearchPrep::Immediate(resp, visible, version) => (resp, visible, version),
        SearchPrep::Full(plan) => {
            let (results, visible, version) = execute_plugin_search(state, plan, &mut |_, _, _| {});
            (json!({"ok": true, "results": results}), visible, version)
        }
    }
}

/// Streaming search (T9, `"stream":true` only): writes the apps chunk,
/// one chunk per plugin as it finishes (tagged with the query), and a
/// final chunk carrying the full ordered results. Empty/apps-only
/// queries write a single legacy-shaped line.
pub(super) fn handle_search_streaming(
    state: &Mutex<DaemonState>,
    msg: &Value,
    write_line: &mut dyn FnMut(&Value),
) {
    match prepare_search(state, msg) {
        SearchPrep::Immediate(resp, _, _) => write_line(&resp),
        SearchPrep::Full(plan) => {
            let query = plan.query.clone();
            write_line(&json!({
                "ok": true,
                "query": query,
                "final": false,
                "results": plan.apps_results,
            }));
            let (results, _, _) =
                execute_plugin_search(state, plan, &mut |_idx, plugin_id, items| {
                    if let Some(items) = items {
                        if !items.is_empty() {
                            write_line(&json!({
                                "ok": true,
                                "query": query,
                                "final": false,
                                "plugin": plugin_id,
                                "items": items,
                            }));
                        }
                    }
                });
            write_line(&json!({
                "ok": true,
                "query": query,
                "final": true,
                "results": results,
            }));
        }
    }
}

fn apply_plugin_effects(
    state: &Mutex<DaemonState>,
    result: &Value,
    visible: &mut bool,
    version: &mut u64,
    gui_effects: &mut Vec<Value>,
) -> Option<Value> {
    let raw_effects = result.get("effects")?;
    let effects: Vec<neoscope_plugin_sdk::Effect> =
        match serde_json::from_value(raw_effects.clone()) {
            Ok(v) => v,
            Err(e) => {
                return Some(json!({"ok": false, "error": format!("invalid plugin effects: {e}")}));
            }
        };
    for effect in effects {
        match effect {
            neoscope_plugin_sdk::Effect::ClearCache => {
                let (resp, v, ver) = super::lifecycle::handle_clear_cache_unlocked(state);
                *visible = v;
                *version = ver;
                if resp.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Some(resp);
                }
            }
            neoscope_plugin_sdk::Effect::SetTheme { name } => {
                match super::lifecycle::apply_set_theme_effect(state, &name) {
                    Ok((v, ver)) => {
                        *visible = v;
                        *version = ver;
                    }
                    Err(e) => {
                        return Some(json!({"ok": false, "error": e}));
                    }
                }
            }
            neoscope_plugin_sdk::Effect::SetQuery { query } => {
                let trimmed = query.trim();
                if trimmed.is_empty() {
                    return Some(
                        json!({"ok": false, "error": "set_query effect requires a non-empty query"}),
                    );
                }
                let query: String = trimmed.chars().take(512).collect();
                gui_effects.push(json!({"type": "set_query", "query": query}));
            }
        }
    }
    None
}

pub(super) fn handle_activate_unlocked(
    state: &Mutex<DaemonState>,
    msg: &Value,
) -> (Value, bool, u64) {
    let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
    let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));
    let secondary = msg
        .get("secondary")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (prepared, visible, version) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        (prepare_plugin_exec(&st, plugin_id), st.visible, st.version)
    };

    let (plugin_dir, exec, section, options) = match prepared {
        Ok(v) => v,
        Err(resp) => return (resp, visible, version),
    };
    // Waits for the plugin instead of failing while a search owns it (T1).
    let (mut proc, gate) =
        match acquire_plugin_proc(state, plugin_id, &plugin_dir, &exec, &section, &options) {
            Ok(v) => v,
            Err(e) => {
                let st = lock_state(state);
                return (json!({"ok": false, "error": e}), st.visible, st.version);
            }
        };
    match proc.activate(payload, secondary, plugin_host::DEFAULT_TIMEOUT) {
        Ok(result) => {
            // Release the plugin gate before running effects so effects like
            // `clear_cache` can acquire plugins without deadlocking.
            let (mut visible, mut version) = finish_plugin_run(state, plugin_id, &gate, proc);
            if result.get("ok").and_then(Value::as_bool) == Some(false) {
                let err = result
                    .get("error")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("plugin activation failed")
                    .to_string();
                return (
                    json!({"ok": false, "error": err, "result": result}),
                    visible,
                    version,
                );
            }
            let mut gui_effects: Vec<Value> = Vec::new();
            if let Some(err_resp) =
                apply_plugin_effects(state, &result, &mut visible, &mut version, &mut gui_effects)
            {
                return (err_resp, visible, version);
            }
            let mut resp = json!({"ok": true, "result": result});
            if !gui_effects.is_empty() {
                resp["guiEffects"] = json!(gui_effects);
            }
            (resp, visible, version)
        }
        Err(e) => {
            let (visible, version) = fail_plugin_run(state, plugin_id, &gate, proc);
            (json!({"ok": false, "error": e}), visible, version)
        }
    }
}

pub(super) fn handle_action_unlocked(
    state: &Mutex<DaemonState>,
    msg: &Value,
) -> (Value, bool, u64) {
    let plugin_id = msg.get("plugin").and_then(Value::as_str).unwrap_or("");
    let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
    let payload = msg.get("payload").cloned().unwrap_or_else(|| json!({}));

    let (prepared, visible, version) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        let res = if action.trim().is_empty() {
            Err(json!({"ok": false, "error": "missing action"}))
        } else {
            prepare_plugin_exec(&st, plugin_id)
        };
        (res, st.visible, st.version)
    };

    let (plugin_dir, exec, section, options) = match prepared {
        Ok(v) => v,
        Err(resp) => return (resp, visible, version),
    };
    let (mut proc, gate) =
        match acquire_plugin_proc(state, plugin_id, &plugin_dir, &exec, &section, &options) {
            Ok(v) => v,
            Err(e) => {
                let st = lock_state(state);
                return (json!({"ok": false, "error": e}), st.visible, st.version);
            }
        };
    match proc.action(action, payload, plugin_host::DEFAULT_TIMEOUT) {
        Ok(result) => {
            let handled = result
                .get("handled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (mut visible, mut version) = finish_plugin_run(state, plugin_id, &gate, proc);
            let mut gui_effects: Vec<Value> = Vec::new();
            if let Some(err_resp) =
                apply_plugin_effects(state, &result, &mut visible, &mut version, &mut gui_effects)
            {
                return (err_resp, visible, version);
            }
            (
                json!({"ok": true, "handled": handled, "result": result}),
                visible,
                version,
            )
        }
        Err(e) => {
            let (visible, version) = fail_plugin_run(state, plugin_id, &gate, proc);
            (json!({"ok": false, "error": e}), visible, version)
        }
    }
}

impl DaemonState {
    /// Stop (best effort) and forget all persistent plugin sessions,
    /// including their restart budgets. Used on `reload` and daemon exit.
    pub fn stop_all_plugins(&mut self) {
        for (_, mut session) in self.plugin_sessions.drain() {
            if let Some(mut proc) = session.proc.take() {
                let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            }
        }
    }

    /// Take the session process for `plugin_id` if one is running.
    /// Caller must already hold the plugin's gate. `Ok(None)` means the
    /// caller should spawn (outside the global lock); `Err` is the
    /// restart-limit message.
    pub(super) fn take_ready_plugin_proc(
        &mut self,
        plugin_id: &str,
    ) -> Result<Option<PluginProcess>, String> {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        if let Some(proc) = session.proc.as_mut() {
            if !proc.is_running() {
                session.proc = None;
                session.consecutive_failures = session.consecutive_failures.saturating_add(1);
            }
        }
        if let Some(proc) = session.proc.take() {
            return Ok(Some(proc));
        }
        if session.consecutive_failures >= MAX_PLUGIN_RESTARTS {
            return Err(format!(
                "plugin {plugin_id} restart limit exceeded after {} consecutive failures",
                session.consecutive_failures
            ));
        }
        Ok(None)
    }

    /// Return a process whose run succeeded to its session and reset its
    /// consecutive-failure counter. Caller releases the gate afterwards.
    pub(super) fn finish_plugin_search_success(
        &mut self,
        plugin_id: &str,
        proc: PluginProcess,
    ) -> Option<PluginProcess> {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        let previous = session.proc.replace(proc);
        session.consecutive_failures = 0;
        previous
    }

    /// Count one consecutive failure for `plugin_id` after a failed run.
    /// Caller releases the gate afterwards.
    pub(super) fn record_plugin_search_failure(&mut self, plugin_id: &str) {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        session.consecutive_failures = session.consecutive_failures.saturating_add(1);
    }
}

fn spawn_and_init(
    plugin_dir: &Path,
    exec: &str,
    section: &Value,
    options: &Value,
) -> Result<PluginProcess, String> {
    let mut proc = PluginProcess::spawn(plugin_dir, exec)?;
    proc.init(
        plugin_dir,
        section.clone(),
        options.clone(),
        plugin_host::DEFAULT_TIMEOUT,
    )?;
    Ok(proc)
}

/// Claim a plugin for activate/action/clear_cache: wait on its gate
/// (without holding the global lock), then reuse the session process or
/// spawn a new one. On success the caller owns the gate and must release
/// it via [`finish_plugin_run`]/[`fail_plugin_run`] (or `gate.release()`
/// after updating the session); on error the gate is already released.
pub(super) fn acquire_plugin_proc(
    state: &Mutex<DaemonState>,
    plugin_id: &str,
    plugin_dir: &Path,
    exec: &str,
    section: &Value,
    options: &Value,
) -> Result<(PluginProcess, Arc<PluginGate>), String> {
    let gate = {
        let mut st = lock_state(state);
        st.plugin_sessions
            .entry(plugin_id.to_string())
            .or_default()
            .gate
            .clone()
    };
    gate.acquire();
    let ready = {
        let mut st = lock_state(state);
        st.take_ready_plugin_proc(plugin_id)
    };
    match ready {
        Ok(Some(proc)) => Ok((proc, gate)),
        Ok(None) => match spawn_and_init(plugin_dir, exec, section, options) {
            Ok(proc) => Ok((proc, gate)),
            Err(e) => {
                {
                    let mut st = lock_state(state);
                    st.record_plugin_search_failure(plugin_id);
                }
                gate.release();
                Err(e)
            }
        },
        Err(e) => {
            gate.release();
            Err(e)
        }
    }
}

/// Return a successfully used process to its session, then release its
/// gate. Returns `(visible, version)` for the IPC reply.
pub(super) fn finish_plugin_run(
    state: &Mutex<DaemonState>,
    plugin_id: &str,
    gate: &Arc<PluginGate>,
    proc: PluginProcess,
) -> (bool, u64) {
    let (visible, version, previous) = {
        let mut st = lock_state(state);
        let previous = st.finish_plugin_search_success(plugin_id, proc);
        (st.visible, st.version, previous)
    };
    gate.release();
    if let Some(mut prev) = previous {
        std::thread::spawn(move || {
            let _ = prev.shutdown(plugin_host::DEFAULT_TIMEOUT);
        });
    }
    (visible, version)
}

/// Shut down a failed process, record the failure, then release its gate.
pub(super) fn fail_plugin_run(
    state: &Mutex<DaemonState>,
    plugin_id: &str,
    gate: &Arc<PluginGate>,
    mut proc: PluginProcess,
) -> (bool, u64) {
    let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
    let (visible, version) = {
        let mut st = lock_state(state);
        st.record_plugin_search_failure(plugin_id);
        (st.visible, st.version)
    };
    gate.release();
    (visible, version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{DiscoveredPlugin, PluginManifest, PluginSource};
    use std::time::Duration;

    const SLOW_PLUGIN: &str = r#"#!/usr/bin/env python3
import sys, json, time, os
LOG = "__LOG__"
for line in sys.stdin:
    if not line.strip():
        continue
    req = json.loads(line)
    method, rid, params = req.get("method"), req.get("id"), req.get("params") or {}
    if method == "init":
        with open(LOG, "a") as f:
            f.write("spawn\n")
        result = {}
    elif method == "search":
        time.sleep(0.3)
        q = params.get("query", "")
        result = {"items": [{"kind": "plugin", "plugin": "slow",
                              "title": "slow:" + q, "payload": {"query": q}}]}
    elif method == "activate":
        result = {"activated": True}
    else:
        result = {}
    sys.stdout.write(json.dumps({"id": rid, "result": result}) + "\n")
    sys.stdout.flush()
    if method == "shutdown":
        break
"#;

    /// T1 acceptance: with a 300 ms fake plugin, a second overlapping
    /// search returns the plugin's results for its own query, `activate`
    /// during a search succeeds, and only one process is ever spawned.
    #[test]
    fn overlapping_search_returns_latest_results_and_activate_waits() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("neoscope-t1-test-{}", std::process::id()));
        let plugin_dir = dir.join("slow");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let log = dir.join("spawns.log");
        let script = plugin_dir.join("slow.py");
        std::fs::write(
            &script,
            SLOW_PLUGIN.replace("__LOG__", &log.to_string_lossy()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let state = Arc::new(Mutex::new(DaemonState {
            plugins: vec![DiscoveredPlugin {
                manifest: PluginManifest {
                    id: "slow".to_string(),
                    name: "Slow".to_string(),
                    version: "1.0.0".to_string(),
                    enabled: true,
                    description: String::new(),
                    icon: String::new(),
                    search_bar_icon: String::new(),
                    show_when: "always".to_string(),
                    exec: Some("slow.py".to_string()),
                    command_prefixes: Vec::new(),
                    command_placeholder: String::new(),
                    after: None,
                    raw: serde_json::Map::new(),
                },
                dir: plugin_dir,
                source: PluginSource::Bundled,
            }],
            ..Default::default()
        }));

        let spawn_search = |query: &'static str| {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                handle_search_unlocked(&state, &json!({"cmd": "search", "query": query})).0
            })
        };

        let first = spawn_search("first");
        // Wait until the plugin process is up and inside its 300 ms search.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !log.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "fake plugin never spawned"
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        let second = spawn_search("second");
        let act_state = Arc::clone(&state);
        let activate = std::thread::spawn(move || {
            handle_activate_unlocked(
                &act_state,
                &json!({"cmd": "activate", "plugin": "slow", "payload": {}}),
            )
            .0
        });

        let first_resp = first.join().unwrap();
        let second_resp = second.join().unwrap();
        let activate_resp = activate.join().unwrap();
        let spawns = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            spawns.lines().count(),
            1,
            "expected exactly one plugin process, got: {spawns}"
        );

        let has_slow_title = |resp: &Value, title: &str| {
            resp.get("results")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items.iter().any(|item| {
                        item.get("plugin").and_then(Value::as_str) == Some("slow")
                            && item.get("title").and_then(Value::as_str) == Some(title)
                    })
                })
        };
        assert!(has_slow_title(&first_resp, "slow:first"), "{first_resp}");
        assert!(
            has_slow_title(&second_resp, "slow:second"),
            "latest query lost its plugin results: {second_resp}"
        );
        assert_eq!(
            activate_resp.get("ok"),
            Some(&json!(true)),
            "activate during search failed: {activate_resp}"
        );
    }

    /// T9 streaming: the fast plugin's chunk is emitted before the slow
    /// (300 ms) plugin's chunk, and the final line carries the full
    /// results in plugin order.
    #[test]
    fn streaming_search_emits_fast_plugin_chunk_before_slow() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("neoscope-t9-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let make_plugin = |id: &str, sleep: &str| {
            let plugin_dir = dir.join(id);
            std::fs::create_dir_all(&plugin_dir).unwrap();
            let script = plugin_dir.join("fake.py");
            std::fs::write(
                &script,
                SLOW_PLUGIN
                    .replace("time.sleep(0.3)", &format!("time.sleep({sleep})"))
                    .replace("\"slow\"", &format!("\"{id}\"")),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            DiscoveredPlugin {
                manifest: PluginManifest {
                    id: id.to_string(),
                    name: id.to_string(),
                    version: "1.0.0".to_string(),
                    enabled: true,
                    description: String::new(),
                    icon: String::new(),
                    search_bar_icon: String::new(),
                    show_when: "always".to_string(),
                    exec: Some("fake.py".to_string()),
                    command_prefixes: Vec::new(),
                    command_placeholder: String::new(),
                    after: None,
                    raw: serde_json::Map::new(),
                },
                dir: plugin_dir,
                source: PluginSource::Bundled,
            }
        };
        // Plugin order is [slow, fast]; finish order must be [fast, slow].
        let state = Mutex::new(DaemonState {
            plugins: vec![make_plugin("slow", "0.3"), make_plugin("fast", "0")],
            ..Default::default()
        });

        let mut lines: Vec<Value> = Vec::new();
        handle_search_streaming(
            &state,
            &json!({"cmd": "search", "query": "hello", "stream": true}),
            &mut |line| lines.push(line.clone()),
        );
        let _ = std::fs::remove_dir_all(&dir);

        assert!(lines.len() >= 3, "expected apps+2 chunks+final: {lines:?}");
        // Line 0: apps chunk tagged with the query, not final.
        assert_eq!(lines[0].get("final"), Some(&json!(false)), "{lines:?}");
        assert_eq!(lines[0].get("query"), Some(&json!("hello")), "{lines:?}");
        let chunk_plugin = |v: &Value| v.get("plugin").and_then(Value::as_str).map(str::to_string);
        let chunk_pos = |id: &str| {
            lines
                .iter()
                .position(|l| {
                    l.get("final") != Some(&json!(true)) && chunk_plugin(l).as_deref() == Some(id)
                })
                .unwrap_or_else(|| panic!("no chunk for {id}: {lines:?}"))
        };
        assert!(
            chunk_pos("fast") < chunk_pos("slow"),
            "fast plugin chunk must arrive before slow plugin chunk: {lines:?}"
        );
        let last = lines.last().unwrap();
        assert_eq!(last.get("final"), Some(&json!(true)), "{lines:?}");
        let titles: Vec<String> = last
            .get("results")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(|item| {
                item.get("title")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        // SLOW_PLUGIN titles are "slow:<query>" regardless of plugin id;
        // both plugins emit it, so assert count/order by plugin field.
        let plugins: Vec<String> = last
            .get("results")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(|item| {
                item.get("plugin")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        assert_eq!(
            plugins,
            vec!["slow".to_string(), "fast".to_string()],
            "{last}"
        );
        assert_eq!(titles.len(), 2, "{last}");
    }

    #[test]
    fn test_plugin_can_use_confirm_and_clear_cache_effect() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "neoscope-protocol-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("events.log");
        let script = dir.join("plugin.py");
        let py = r#"#!/usr/bin/env python3
import sys, json
LOG = "__LOG__"
for line in sys.stdin:
    if not line.strip():
        continue
    req = json.loads(line)
    method, rid, params = req.get("method"), req.get("id"), req.get("params") or {}
    if method == "init":
        result = {}
    elif method == "activate":
        payload = params.get("payload") or {}
        if not payload.get("confirmed"):
            result = {
                "confirm": {
                    "message": "Press Enter again to confirm",
                    "payload": {"id": payload.get("id"), "confirmed": True},
                }
            }
        else:
            result = {"effects": [{"type": "clear_cache"}]}
    elif method == "clear_cache":
        with open(LOG, "a") as f:
            f.write("clear_cache\n")
        result = {"cleared": True}
    else:
        result = {}
    sys.stdout.write(json.dumps({"id": rid, "result": result}) + "\n")
    sys.stdout.flush()
    if method == "shutdown":
        break
"#
        .replace("__LOG__", &log.to_string_lossy());
        std::fs::write(&script, py).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let state = Arc::new(Mutex::new(DaemonState {
            plugins: vec![DiscoveredPlugin {
                dir: dir.clone(),
                source: PluginSource::User,
                manifest: PluginManifest {
                    id: "proto-test".to_string(),
                    name: "proto-test".to_string(),
                    version: "1.0.0".to_string(),
                    enabled: true,
                    description: String::new(),
                    icon: String::new(),
                    search_bar_icon: String::new(),
                    show_when: "always".to_string(),
                    exec: Some(script.to_string_lossy().into_owned()),
                    command_prefixes: Vec::new(),
                    command_placeholder: String::new(),
                    after: None,
                    raw: serde_json::Map::new(),
                },
            }],
            ..DaemonState::default()
        }));

        // First press returns confirm prompt without running effects.
        let (first, _, _) = handle_activate_unlocked(
            &state,
            &json!({"cmd": "activate", "plugin": "proto-test", "payload": {"id": "example"}}),
        );
        assert_eq!(first.get("ok"), Some(&json!(true)), "{first}");
        let confirm = first
            .get("result")
            .and_then(|r| r.get("confirm"))
            .expect("confirm field missing");
        assert_eq!(
            confirm.get("message"),
            Some(&json!("Press Enter again to confirm"))
        );
        let next_payload = confirm.get("payload").cloned().unwrap();
        assert!(
            !log.exists(),
            "clear_cache should not run before confirmation"
        );

        // Second press with confirmed payload triggers clear_cache effect without deadlocking.
        let (second, _, _) = handle_activate_unlocked(
            &state,
            &json!({"cmd": "activate", "plugin": "proto-test", "payload": next_payload}),
        );
        assert_eq!(second.get("ok"), Some(&json!(true)), "{second}");
        let log_contents = std::fs::read_to_string(&log).unwrap();
        assert_eq!(log_contents.trim(), "clear_cache");

        state.lock().unwrap().stop_all_plugins();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn activate_turns_inner_ok_false_into_outer_error() {
        let dir = std::env::temp_dir().join(format!(
            "neoscope-f3-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fail.py");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys
for line in sys.stdin:
    req = json.loads(line)
    m = req.get("method")
    if m == "init":
        res = {"ready": True}
    elif m == "activate":
        res = {"ok": False, "error": "inner failure", "effects": [{"type": "clear_cache"}]}
    elif m == "shutdown":
        res = {"ok": True}
    else:
        res = {}
    sys.stdout.write(json.dumps({"id": req["id"], "result": res}) + "\n")
    sys.stdout.flush()
    if m == "shutdown":
        break
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
        }

        let state = Mutex::new(DaemonState {
            plugins: vec![crate::plugins::DiscoveredPlugin {
                dir: dir.clone(),
                source: PluginSource::User,
                manifest: crate::plugins::PluginManifest {
                    id: "fail-test".to_string(),
                    name: "Fail Test".to_string(),
                    version: "1.0.0".to_string(),
                    enabled: true,
                    description: String::new(),
                    icon: String::new(),
                    search_bar_icon: String::new(),
                    show_when: "always".to_string(),
                    exec: Some(script.to_string_lossy().into_owned()),
                    command_prefixes: Vec::new(),
                    command_placeholder: String::new(),
                    after: None,
                    raw: serde_json::Map::new(),
                },
            }],
            ..DaemonState::default()
        });

        let (resp, _, _) = handle_activate_unlocked(
            &state,
            &json!({"cmd": "activate", "plugin": "fail-test", "payload": {"id": "x"}}),
        );
        assert_eq!(resp.get("ok"), Some(&json!(false)), "{resp}");
        assert_eq!(resp.get("error"), Some(&json!("inner failure")));

        state.lock().unwrap().stop_all_plugins();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod app_row_tests {
    use super::*;
    use crate::apps::{DesktopEntry, WindowInfo};

    fn app() -> DesktopEntry {
        DesktopEntry {
            id: "firefox.desktop".to_string(),
            name: "Firefox".to_string(),
            name_lower: "firefox".to_string(),
            exec: "firefox %u".to_string(),
            exec_lower: "firefox %u".to_string(),
            exec_tokens: vec!["firefox".to_string(), "%u".to_string()],
            icon: "firefox".to_string(),
            terminal: false,
        }
    }

    #[test]
    fn active_app_row_gets_badge_window_title_and_id() {
        let win = WindowInfo {
            id: "0_abc".to_string(),
            title: "Firefox — Home".to_string(),
            app: "firefox".to_string(),
        };
        let row = app_result_row(&app(), Some(&win));
        assert_eq!(row["subtitle"], json!("Firefox — Home"));
        assert_eq!(row["badges"], json!(["Active"]));
        assert_eq!(row["payload"]["windowId"], json!("0_abc"));
        assert_eq!(row["payload"]["exec"], json!("firefox %u"));
    }

    #[test]
    fn inactive_app_row_keeps_exec_subtitle_without_badge() {
        let row = app_result_row(&app(), None);
        assert_eq!(row["subtitle"], json!("firefox %u"));
        assert!(row.get("badges").is_none());
        assert!(row["payload"].get("windowId").is_none());
    }

    #[test]
    fn app_row_opts_into_window_completion() {
        let row = app_result_row(&app(), None);
        let expected = ["win", "dow"].concat();
        assert_eq!(
            row["launch"]["completion"].as_str(),
            Some(expected.as_str())
        );
    }

    #[test]
    fn manifest_launch_defaults_merge_without_overriding_row_values() {
        let completion_window = ["win", "dow"].concat();
        let defaults = json!({"completion": "timed", "durationMs": 1000, "message": "Wait"});
        let mut items = vec![
            json!({"title": "inherits"}),
            json!({"title": "overrides", "launch": {"completion": completion_window, "indicator": "none"}}),
        ];
        apply_launch_defaults(&mut items, &defaults);
        assert_eq!(items[0]["launch"]["completion"], json!("timed"));
        assert_eq!(items[0]["launch"]["durationMs"], json!(1000));
        assert_eq!(
            items[1]["launch"]["completion"].as_str(),
            Some(completion_window.as_str())
        );
        assert_eq!(items[1]["launch"]["indicator"], json!("none"));
        assert_eq!(items[1]["launch"]["durationMs"], json!(1000));
    }
}

#[cfg(test)]
mod set_query_effect_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn set_query_effect_is_forwarded_to_gui() {
        let state = Arc::new(Mutex::new(DaemonState::default()));
        let result = json!({"effects": [{"type": "set_query", "query": "  /ssh  "}]});
        let mut visible = true;
        let mut version = 0;
        let mut gui = Vec::new();
        assert!(
            apply_plugin_effects(&state, &result, &mut visible, &mut version, &mut gui).is_none()
        );
        assert_eq!(gui, vec![json!({"type": "set_query", "query": "/ssh"})]);

        let bad = json!({"effects": [{"type": "set_query", "query": "   "}]});
        let mut bad_gui = Vec::new();
        assert!(
            apply_plugin_effects(&state, &bad, &mut visible, &mut version, &mut bad_gui).is_some()
        );
    }
}
