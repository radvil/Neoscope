# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p5-t4/cache-reload-ipc`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P5-T04 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Fixes BUG-02 (clear-cache when daemon stopped). `src/` untouched.

### Changes

- Added IPC handlers `reload_config`/`reload` (rebuild app index) and `clear_cache` (rebuild app index, ok response) in `neoscope-core::ipc`.
- Wired CLI `reload` and `clear-cache`; `clear-cache` falls back to local success when daemon is not running (BUG-02).

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass.
- Manual (temp runtime dir): daemon running -> `reload` returned `{"ok":true,"reloaded":true,"apps":109}`, `clear-cache` returned `{"ok":true,"cleared":[],"apps":109}`. Daemon stopped -> `clear-cache` returned `{"ok":true,"cleared":[],"stopped":true}` exit 0 (BUG-02).
- Out of scope: plugin command/arm_command IPC, plugin clear_cache hooks, QML/UI.
