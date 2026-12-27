# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p6-t6/gui-plugin-activate`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P6-T06 scope only: daemon IPC for result activation (plugin activate/action path via plugin host) and GUI wiring for `launchResult`/`activateAction`; no QML changes, no command palette/arm_command UI, no real evdev capture.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy).

### Changes

- `rs/crates/core/src/plugin_host.rs`: added `PluginProcess::activate(...)` and `PluginProcess::action(...)` JSONL helpers (same timeout/error isolation pattern as search).
- `rs/crates/core/src/ipc.rs`: added daemon IPC commands `activate` and `action` (lookup plugin by id, spawn/init/call/shutdown via plugin host). Existing `launch`/app path unchanged.
- `rs/crates/gui/src/ipc_bridge.rs`: added FFI `neoscope_gui_activate(plugin,payload_json,secondary)` and `neoscope_gui_action(plugin,action,payload_json)` sending daemon IPC.
- `rs/crates/gui/src/gui_backend.cpp`: wired `launchResult` to keep exec->launch path, else plugin->activate (passes payload+secondary, hides on success); wired `activateAction` to daemon action IPC. No QML changes.
- `rs/plugins/calculator/src/main.rs`: added `activate` handler (copies result, or `expression = value` when secondary) with wl-copy/xclip/xsel clipboard fallback (no shell). Rebuilt extras binary locally via `scripts/dev-plugins.sh` (binary is gitignored).

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Smoke (no GUI): calculator plugin stdio JSONL `init/search/activate(shutdown)` returned `{"ok":true,"copied":"4"}` for `2+2` activate.
- Manual owner check required (temp runtime): calculator result Enter copies/activates without crash; app launch still works. `src/` unchanged.
