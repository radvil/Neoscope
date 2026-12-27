# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p5-t5/command-ipc`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P5-T05 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). `src/` untouched.

### Changes

- Added IPC handlers `commands` (empty list), `command` (missing/unknown name error), and `arm_command` (missing/unknown name error) with Audit-shaped responses.
- Wired CLI `commands` and `command <name>` for manual checks.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass.
- Manual (temp runtime dir): `commands` -> `{"ok":true,"commands":[]}`; `command foo` -> unknown-command error; `arm_command foo` (raw IPC) -> unknown-command error; `ping` still ok.
- Out of scope: real plugin command registry/execution (P5-T06), dangerous-command confirmation flow with real commands, QML/UI.
