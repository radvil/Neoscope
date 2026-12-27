# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p6-t4/gui-daemon-visibility`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P6-T04 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Uses rs socket only. `src/` unchanged.

### Changes

- Added daemon IPC `state` response (`visible/seed/version/buffer`) in `neoscope-core::ipc`.
- GUI polls daemon state (~250ms): shows/injects seed on daemon open/toggle, hides on daemon hide. GUI notifies daemon on local hide/launch (`hide` IPC) to avoid reopen loop.
- Keeps startup-visible behavior when daemon is not running.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope-gui` pass.
- Smoke (offscreen): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` loaded QML with no error/warning/failed lines (exit 124).
- Manual owner check needed (temp runtime): start rs daemon + GUI, run `neoscope open hello` / `hide` / `toggle` and confirm GUI reacts. No real live socket used.
- Out of scope: buffer-key live injection into GUI, plugin action/command activation, QML changes.
