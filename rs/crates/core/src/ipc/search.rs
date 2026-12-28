//! Plugin session lifecycle and unlocked concurrent search/activate/action handlers.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::{lock_state, DaemonState, MAX_PLUGIN_RESTARTS};
use crate::apps;
use crate::plugin_host::{self, PluginProcess};

enum PreparedPluginJob {
    Ready {
        plugin_id: String,
        proc: PluginProcess,
        section: Value,
        options: Value,
    },
    Spawn {
        plugin_id: String,
        plugin_dir: PathBuf,
        exec: String,
        section: Value,
        options: Value,
    },
}

impl PreparedPluginJob {
    fn plugin_id(&self) -> &str {
        match self {
            Self::Ready { plugin_id, .. } | Self::Spawn { plugin_id, .. } => plugin_id,
        }
    }
}

type PluginJobOutcome = Result<(PluginProcess, Result<Value, String>), String>;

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
    let options = plugin
        .manifest
        .raw
        .get("options")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    Ok((plugin.dir.clone(), exec, section, options))
}

fn command_prefix_matches(trimmed_lower: &str, prefixes: &[String]) -> bool {
    if trimmed_lower == "/" {
        return true;
    }
    prefixes.iter().any(|prefix| {
        let lp = prefix.to_lowercase();
        if lp.starts_with(trimmed_lower) {
            return true;
        }
        if lp.ends_with(' ') || lp.ends_with(':') {
            trimmed_lower.starts_with(&lp)
        } else {
            trimmed_lower == lp
                || (trimmed_lower.starts_with(&lp)
                    && matches!(trimmed_lower.as_bytes().get(lp.len()), Some(b' ' | b':')))
        }
    })
}

pub(super) fn handle_search_unlocked(
    state: &Mutex<DaemonState>,
    msg: &Value,
) -> (Value, bool, u64) {
    let timing_start = std::time::Instant::now();
    let query = msg.get("query").and_then(Value::as_str).unwrap_or("");
    let apps_only = msg.get("appsOnly").and_then(Value::as_bool) == Some(true);
    let trimmed_lower = query.trim_start().to_lowercase();
    let command_mode = trimmed_lower.starts_with('/');

    enum Slot {
        Failed(String, String),
        Job(usize),
    }

    let (mut results, jobs, slots, reload_gen, commands_payload, plugins_start) = {
        let mut st = lock_state(state);
        st.flush_if_expired();
        let limit = msg
            .get("limit")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(st.config.max_results as usize);
        let results: Vec<Value> = if command_mode {
            Vec::new()
        } else {
            apps::search_apps(&st.apps, query, limit)
                .into_iter()
                .map(|app| {
                    json!({
                        "kind": "app",
                        "plugin": "",
                        "title": app.name,
                        "subtitle": app.exec,
                        "icon": app.icon,
                        "searchBarIcon": "",
                        "uiSlot": "",
                        "payload": {"exec": app.exec, "terminal": app.terminal}
                    })
                })
                .collect()
        };

        if query.trim().is_empty() {
            crate::timing::log_line(format!(
                "daemon search empty total={:.2}ms results={}",
                timing_start.elapsed().as_secs_f64() * 1000.0,
                results.len()
            ));
            return (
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
            return (
                json!({"ok": true, "results": results}),
                st.visible,
                st.version,
            );
        }

        let plugins_start = std::time::Instant::now();
        let app_count = results.len();
        let plugin_order: Vec<usize> = if command_mode {
            (0..st.plugins.len()).collect()
        } else {
            crate::plugins::order_for_normal_search(&st.plugins)
        };

        let mut jobs: Vec<PreparedPluginJob> = Vec::new();
        let mut slots: Vec<Slot> = Vec::new();
        for idx in plugin_order {
            let (plugin_id, plugin_dir, exec, options) = {
                let plugin = &st.plugins[idx];
                if command_mode
                    && (plugin.manifest.command_prefixes.is_empty()
                        || !command_prefix_matches(
                            &trimmed_lower,
                            &plugin.manifest.command_prefixes,
                        ))
                {
                    continue;
                }
                if plugin.manifest.show_when == "no_results" && app_count > 0 {
                    continue;
                }
                let Some(exec) = plugin.manifest.exec.clone() else {
                    continue;
                };
                let options = plugin
                    .manifest
                    .raw
                    .get("options")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Default::default()));
                (
                    plugin.manifest.id.clone(),
                    plugin.dir.clone(),
                    exec,
                    options,
                )
            };
            let section = st
                .config
                .plugins
                .get(&plugin_id)
                .cloned()
                .unwrap_or_else(|| Value::Object(Default::default()));

            let session = st.plugin_sessions.entry(plugin_id.clone()).or_default();
            if session.busy {
                // Another concurrent search/clear_cache already owns this
                // plugin; skip it rather than spawning a duplicate process.
                continue;
            }
            if let Some(proc) = session.proc.as_mut() {
                if !proc.is_running() {
                    session.proc = None;
                    session.consecutive_failures = session.consecutive_failures.saturating_add(1);
                }
            }
            if let Some(proc) = session.proc.take() {
                session.busy = true;
                slots.push(Slot::Job(jobs.len()));
                jobs.push(PreparedPluginJob::Ready {
                    plugin_id,
                    proc,
                    section,
                    options,
                });
            } else if session.consecutive_failures >= MAX_PLUGIN_RESTARTS {
                let err = format!(
                    "plugin {plugin_id} restart limit exceeded after {} consecutive failures",
                    session.consecutive_failures
                );
                slots.push(Slot::Failed(plugin_id, err));
            } else {
                session.busy = true;
                slots.push(Slot::Job(jobs.len()));
                jobs.push(PreparedPluginJob::Spawn {
                    plugin_id,
                    plugin_dir,
                    exec,
                    section,
                    options,
                });
            }
        }
        let commands_payload = Value::Array(st.command_list_values());
        (
            results,
            jobs,
            slots,
            st.reload_generation,
            commands_payload,
            plugins_start,
        )
    };

    let job_ids: Vec<String> = jobs.iter().map(|j| j.plugin_id().to_string()).collect();
    let mut outcomes: Vec<Option<PluginJobOutcome>> = (0..jobs.len()).map(|_| None).collect();

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(jobs.len());
        let commands_ref = &commands_payload;
        for job in jobs {
            handles.push(scope.spawn(move || match job {
                PreparedPluginJob::Ready {
                    mut proc,
                    section,
                    options,
                    ..
                } => {
                    let result = proc.search(
                        query,
                        section,
                        options,
                        commands_ref.clone(),
                        plugin_host::DEFAULT_TIMEOUT,
                    );
                    Ok((proc, result))
                }
                PreparedPluginJob::Spawn {
                    plugin_dir,
                    exec,
                    section,
                    options,
                    ..
                } => {
                    let mut proc = PluginProcess::spawn(&plugin_dir, &exec)?;
                    proc.init(
                        &plugin_dir,
                        section.clone(),
                        options.clone(),
                        plugin_host::DEFAULT_TIMEOUT,
                    )?;
                    let result = proc.search(
                        query,
                        section,
                        options,
                        commands_ref.clone(),
                        plugin_host::DEFAULT_TIMEOUT,
                    );
                    Ok((proc, result))
                }
            }));
        }
        for (job_idx, handle) in handles.into_iter().enumerate() {
            if let Ok(outcome) = handle.join() {
                outcomes[job_idx] = Some(outcome);
            }
        }
    });

    let mut procs_to_shutdown: Vec<PluginProcess> = Vec::new();
    let (visible, version) = {
        let mut st = lock_state(state);
        let same_generation = st.reload_generation == reload_gen;
        for slot in slots {
            match slot {
                Slot::Failed(plugin_id, e) => {
                    eprintln!("warning: plugin {plugin_id} search failed: {e}");
                }
                Slot::Job(job_idx) => {
                    let plugin_id = &job_ids[job_idx];
                    match outcomes[job_idx].take() {
                        Some(Ok((proc, Ok(result)))) => {
                            let items = result
                                .get("items")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            if same_generation {
                                if let Some(prev) = st.finish_plugin_search_success(plugin_id, proc)
                                {
                                    procs_to_shutdown.push(prev);
                                }
                            } else {
                                procs_to_shutdown.push(proc);
                            }
                            results.extend(items);
                        }
                        Some(Ok((proc, Err(e)))) => {
                            eprintln!("warning: plugin {plugin_id} search failed: {e}");
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                            procs_to_shutdown.push(proc);
                        }
                        Some(Err(e)) => {
                            eprintln!("warning: plugin {plugin_id} search failed: {e}");
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                        }
                        None => {
                            eprintln!(
                                "warning: plugin {plugin_id} search failed: worker thread panicked"
                            );
                            if same_generation {
                                st.record_plugin_search_failure(plugin_id);
                            }
                        }
                    }
                }
            }
        }
        for plugin_id in &job_ids {
            if let Some(session) = st.plugin_sessions.get_mut(plugin_id) {
                session.busy = false;
            }
        }
        (st.visible, st.version)
    };

    if !procs_to_shutdown.is_empty() {
        std::thread::spawn(move || {
            for mut proc in procs_to_shutdown {
                let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            }
        });
    }

    crate::timing::log_line(format!(
        "daemon search full total={:.2}ms plugins={:.2}ms results={} command_mode={}",
        timing_start.elapsed().as_secs_f64() * 1000.0,
        plugins_start.elapsed().as_secs_f64() * 1000.0,
        results.len(),
        command_mode
    ));
    (json!({"ok": true, "results": results}), visible, version)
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
    let mut proc = {
        let mut st = lock_state(state);
        match st.take_plugin_proc(plugin_id, &plugin_dir, &exec, &section, &options) {
            Ok(p) => p,
            Err(e) => return (json!({"ok": false, "error": e}), visible, version),
        }
    };
    match proc.activate(payload, secondary, plugin_host::DEFAULT_TIMEOUT) {
        Ok(result) => {
            let mut st = lock_state(state);
            let _ = st.finish_plugin_search_success(plugin_id, proc);
            (
                json!({"ok": true, "result": result}),
                st.visible,
                st.version,
            )
        }
        Err(e) => {
            let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            let mut st = lock_state(state);
            st.record_plugin_search_failure(plugin_id);
            (json!({"ok": false, "error": e}), st.visible, st.version)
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
    let mut proc = {
        let mut st = lock_state(state);
        match st.take_plugin_proc(plugin_id, &plugin_dir, &exec, &section, &options) {
            Ok(p) => p,
            Err(e) => return (json!({"ok": false, "error": e}), visible, version),
        }
    };
    match proc.action(action, payload, plugin_host::DEFAULT_TIMEOUT) {
        Ok(result) => {
            let handled = result
                .get("handled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut st = lock_state(state);
            let _ = st.finish_plugin_search_success(plugin_id, proc);
            (
                json!({"ok": true, "handled": handled, "result": result}),
                st.visible,
                st.version,
            )
        }
        Err(e) => {
            let _ = proc.shutdown(plugin_host::DEFAULT_TIMEOUT);
            let mut st = lock_state(state);
            st.record_plugin_search_failure(plugin_id);
            (json!({"ok": false, "error": e}), st.visible, st.version)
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

    /// Take the persistent process for `plugin_id` out of its session for
    /// use by one search/clear_cache, spawning+initializing it only when
    /// absent or no longer running.
    pub(super) fn take_plugin_proc(
        &mut self,
        plugin_id: &str,
        plugin_dir: &Path,
        exec: &str,
        section: &Value,
        options: &Value,
    ) -> Result<PluginProcess, String> {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        if session.busy {
            return Err(format!("plugin {plugin_id} is busy"));
        }

        if let Some(proc) = session.proc.as_mut() {
            if !proc.is_running() {
                session.proc = None;
                session.consecutive_failures = session.consecutive_failures.saturating_add(1);
            }
        }

        if let Some(proc) = session.proc.take() {
            session.busy = true;
            return Ok(proc);
        }
        if session.consecutive_failures >= MAX_PLUGIN_RESTARTS {
            return Err(format!(
                "plugin {plugin_id} restart limit exceeded after {} consecutive failures",
                session.consecutive_failures
            ));
        }
        let mut proc = match PluginProcess::spawn(plugin_dir, exec) {
            Ok(proc) => proc,
            Err(e) => {
                session.consecutive_failures = session.consecutive_failures.saturating_add(1);
                session.busy = false;
                return Err(e);
            }
        };
        if let Err(e) = proc.init(
            plugin_dir,
            section.clone(),
            options.clone(),
            plugin_host::DEFAULT_TIMEOUT,
        ) {
            session.consecutive_failures = session.consecutive_failures.saturating_add(1);
            session.busy = false;
            return Err(e);
        }
        session.busy = true;
        Ok(proc)
    }

    /// Return a process whose search succeeded to its session and reset
    /// its consecutive-failure counter.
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
        session.busy = false;
        previous
    }

    /// Count one consecutive failure for `plugin_id` after a failed search.
    pub(super) fn record_plugin_search_failure(&mut self, plugin_id: &str) {
        let session = self
            .plugin_sessions
            .entry(plugin_id.to_string())
            .or_default();
        session.consecutive_failures = session.consecutive_failures.saturating_add(1);
        session.busy = false;
    }
}
