# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p6-t1/qml-shell`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P6-T01 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). `src/` unchanged.

### Changes

- Added `rs/crates/gui` (`neoscope-gui`) CXX-Qt/Qt6 GUI shell binary. Loads `src/ui/Main.qml` from filesystem (`NEO_SCOPE_UI_DIR`/cwd fallback), registers `image://theme/` provider (QIcon/theme-name/file-path), and installs a stub `backend` context property.
- Stub backend (C++ QObject, moc via build.rs) exposes QML contract used by Main.qml: signals `paletteChanged/visibilityChanged/queryInjected`; methods `searchPosition`, `maxVisibleRows`, `currentPalette` (default palette keys), `uiSlotForResult`, `search`, `keybindingAction`, `activateAction`, `notifyHidden`, `launchResult`, `cycleColorscheme`. Emits `visibilityChanged(true)` on startup for manual check (no daemon wiring).

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope-gui` pass.
- Smoke (not owner screen confirmation): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` printed `neoscope-gui: loading .../src/ui/Main.qml` and produced no error/warning/failed lines before timeout (exit 124). Needs owner manual confirmation on real display.
- Out of scope: daemon IPC wiring, real search/launch results, config/palette reload, plugin slot/action behavior, any `src/` changes.
