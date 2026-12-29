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
        if lp.ends_with(' ') {
            trimmed_lower.starts_with(&lp)
        } else {
            trimmed_lower == lp
                || (trimmed_lower.starts_with(&lp)
                    && matches!(trimmed_lower.as_bytes().get(lp.len()), Some(b' ')))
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

    let (mut results, jobs, reload_gen, commands_payload, plugins_start) = {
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

        let mut jobs: Vec<PluginSearchJob> = Vec::new();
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
                gate,
                search_token,
            });
        }
        let commands_payload = Value::Array(st.command_list_values());
        (
            results,
            jobs,
            st.reload_generation,
            commands_payload,
            plugins_start,
        )
    };

    let job_meta: Vec<(String, Arc<PluginGate>)> = jobs
        .iter()
        .map(|j| (j.plugin_id.clone(), j.gate.clone()))
        .collect();
    let mut outcomes: Vec<Option<PluginSearchOutcome>> = (0..jobs.len()).map(|_| None).collect();

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(jobs.len());
        let commands_ref = &commands_payload;
        for job in jobs {
            handles.push(scope.spawn(move || {
                // Wait without holding the global lock. A superseded
                // search abandons here instead of running a stale query.
                if !job.gate.acquire_search(job.search_token) {
                    return PluginSearchOutcome::Superseded;
                }
                let ready = {
                    let mut st = lock_state(state);
                    st.take_ready_plugin_proc(&job.plugin_id)
                };
                let mut proc = match ready {
                    Ok(Some(proc)) => proc,
                    Ok(None) => {
                        match spawn_and_init(&job.plugin_dir, &job.exec, &job.section, &job.options)
                        {
                            Ok(proc) => proc,
                            Err(e) => return PluginSearchOutcome::SpawnFailed(e),
                        }
                    }
                    Err(e) => return PluginSearchOutcome::RestartLimit(e),
                };
                let result = proc.search(
                    query,
                    job.section,
                    job.options,
                    commands_ref.clone(),
                    plugin_host::DEFAULT_TIMEOUT,
                );
                PluginSearchOutcome::Searched(proc, result)
            }));
        }
        for (job_idx, handle) in handles.into_iter().enumerate() {
            if let Ok(outcome) = handle.join() {
                outcomes[job_idx] = Some(outcome);
            }
        }
    });

    // Every outcome except `Superseded` claimed its gate (a missing
    // outcome panicked, possibly after claiming); remember before taking.
    let gate_claimed: Vec<bool> = outcomes
        .iter()
        .map(|o| !matches!(o, Some(PluginSearchOutcome::Superseded)))
        .collect();

    let mut procs_to_shutdown: Vec<PluginProcess> = Vec::new();
    let (visible, version) = {
        let mut st = lock_state(state);
        let same_generation = st.reload_generation == reload_gen;
        for (job_idx, (plugin_id, _gate)) in job_meta.iter().enumerate() {
            match outcomes[job_idx].take() {
                Some(PluginSearchOutcome::Superseded) => {}
                Some(PluginSearchOutcome::RestartLimit(e))
                | Some(PluginSearchOutcome::SpawnFailed(e)) => {
                    eprintln!("warning: plugin {plugin_id} search failed: {e}");
                    if same_generation {
                        st.record_plugin_search_failure(plugin_id);
                    }
                }
                Some(PluginSearchOutcome::Searched(proc, Ok(result))) => {
                    let items = result
                        .get("items")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    if same_generation {
                        if let Some(prev) = st.finish_plugin_search_success(plugin_id, proc) {
                            procs_to_shutdown.push(prev);
                        }
                    } else {
                        procs_to_shutdown.push(proc);
                    }
                    results.extend(items);
                }
                Some(PluginSearchOutcome::Searched(proc, Err(e))) => {
                    eprintln!("warning: plugin {plugin_id} search failed: {e}");
                    if same_generation {
                        st.record_plugin_search_failure(plugin_id);
                    }
                    procs_to_shutdown.push(proc);
                }
                None => {
                    eprintln!("warning: plugin {plugin_id} search failed: worker thread panicked");
                    if same_generation {
                        st.record_plugin_search_failure(plugin_id);
                    }
                }
            }
        }
        (st.visible, st.version)
    };
    // Release every gate actually claimed (all but superseded) only after
    // session state above is consistent; releases wake the latest waiter.
    for (claimed, (_plugin_id, gate)) in gate_claimed.iter().zip(job_meta.iter()) {
        if *claimed {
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
            let (visible, version) = finish_plugin_run(state, plugin_id, &gate, proc);
            (json!({"ok": true, "result": result}), visible, version)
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
            let (visible, version) = finish_plugin_run(state, plugin_id, &gate, proc);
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
}
