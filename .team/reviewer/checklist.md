# Review Checklist

> Written by the Reviewer.

**Branch:** `p6-t6/gui-plugin-activate`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope -p neoscope-plugin-calculator -p neoscope-gui` pass (1/1). Offscreen smoke (Reviewer-run): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` -> only `neoscope-gui: loading .../src/ui/Main.qml` on output, no QML error/warning/failed lines, exited 124 on timeout (process stayed alive). Daemon raw-IPC checks (temp runtime, temp extras with calculator plugin+binary): activate with payload {"value":"4"} -> `{"ok":true,"result":{"copied":"4","ok":true}}`; activate with payload {"expression":"2+2","value":"4"} + secondary:true -> `{"ok":true,"result":{"copied":"2+2 = 4","ok":true}}`; activate empty payload -> plugin-level missing value (ok=false); missing/unknown plugin -> ok:false errors; action on calculator -> plugin error (unknown method: action); activate on data-only plugin (no exec) -> "plugin 'theme' has no exec"; action with empty action -> missing action. Existing search still works (app rows for "fire"). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; scope limited to P6-T06; no-unit-tests; shared testing policy). Changes listed match diff (`PluginProcess::activate/action` in `rs/crates/core/src/plugin_host.rs`, daemon IPC `activate`/`action` handlers + `plugin_activate`/`plugin_action` in `rs/crates/core/src/ipc.rs`, FFI `neoscope_gui_activate`/`neoscope_gui_action` in `rs/crates/gui/src/ipc_bridge.rs`, `launchResult`/`activateAction` wiring in `rs/crates/gui/src/gui_backend.cpp`, calculator `activate` handler + `copy_to_clipboard`, `.team/programmer/update-summary.md` update). No `src/` changes.
- [x] Owner manual real-display confirmation (acceptance requires it) — Developer/owner confirmed real-display manual check passed (temp runtime): calculator result Enter activated/copied without crash; app launch still works. No code changes since Reviewer PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P6-T06 scope only (result activation for plugin/app results; no QML changes, no full command palette/arm_command UI, no real evdev capture). Launcher path for app results unchanged (shell-free `Command::new` + argv split). `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Static review found no defects in the new activate/action wiring (plugin lookup, exec-presence checks, init/activate/shutdown ordering via plugin host, GUI FFI signatures match, calculator activate semantics correct including `secondary` -> `expr = value`).

## Suggestions

- Plugin-level `ok:false` (e.g., calculator `activate` with empty payload) is wrapped by the daemon as `ok:true` with `result.ok=false`; the GUI FFI treats any daemon `ok:true` as activate success and hides the window. For robustness, consider propagating plugin-level failure to the GUI.
- `action` is not implemented by calculator (plugin returns `unknown method: action`); `activateAction` can only be exercised with plugins that implement `action`. Fine for now.
- `copy_to_clipboard` silently returns false when no clipboard tool (wl-copy/xclip/xsel) is available; the activate response then reports `ok:false` while the daemon still returns `ok:true` (see suggestion above).
