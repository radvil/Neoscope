# Review Checklist

> Written by the Reviewer.

**Branch:** `p6-t2/gui-daemon-search`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Offscreen smoke (Reviewer-run, no rs daemon running): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` -> only `neoscope-gui: loading /media/data/Projects/Personal/Tools/Neoscope/src/ui/Main.qml` on output, no QML error/warning/failed lines, exited 124 on timeout (process stayed alive). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P6-T02 scope, no-unit-tests, shared testing policy, rs socket only/no Python socket, `src/` unchanged). Changes listed match diff (`rs/crates/gui/src/ipc_bridge.rs` FFI search/launch, `gui_backend.cpp` wiring + hide-on-success launch, `main.rs` module, `core/ipc.rs` app row `searchBarIcon/uiSlot` parity, no `src/` changes).
- [x] Owner manual real-display confirmation (acceptance requires it) — Developer/owner confirmed on real display: with rs daemon running, search is live, Enter launches, Esc hides as expected. GUI still starts without daemon but cannot search (expected). No code changes since Reviewer PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; scope limited to GUI search/launch IPC wiring. Uses `neoscope_core::paths::socket_path()` (rs socket) only. No palette/config reload, no kdeglobals watch, no plugin action/command activation, no buffer-key UI injection, no QML changes. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer static/offscreen checks passed; owner confirmed real-display manual check passed (Round 1).

## Suggestions

- Scope mentioned "ping check on startup log" but implementation does not log a daemon ping on startup (not an acceptance criterion; minor scope note).
- `launchResult` is `const` in C++ but emits `visibilityChanged` via `const_cast` (same pre-existing pattern as `cycleColorscheme`); harmless, but worth cleaning up when the backend API is revisited.
- `search`/`launch` FFI do blocking Unix-socket IPC on the GUI thread; acceptable for local socket now, but could become visible latency if daemon/plugin calls stall.
