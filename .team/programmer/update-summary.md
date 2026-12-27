# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p5-t1/ipc-basic`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P5-T01 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Uses separate Rust socket (`neoscope-rs.sock`) / runtime overrides; no live socket/buffer touched.

### Changes

- Added `neoscope-core::ipc`: minimal Unix-socket JSON IPC (`send_request`, `DaemonState`, `serve`) handling `ping/open/toggle/hide` with Audit-shaped JSON responses; stale-socket probe/cleanup on bind; server logs commands/state to stderr.
- Added core path helpers for runtime/socket/buffer (`NEO_SCOPE_RUNTIME_DIR` / `NEO_SCOPE_SOCKET` / `NEO_SCOPE_BUFFER_PATH` overrides).
- Wired `neoscope` CLI commands: `daemon`, `ping`, `open [text]`, `toggle [text]`, `hide` (plus existing manual commands). No QML/UI. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass.
- Manual (temp `NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t1`): started `neoscope daemon` (listening on `neoscope-rs.sock`); `ping` -> `{"ok":true,"visible":false}`; `open hello` -> visible true; `toggle` -> false; `toggle world` -> true; `hide` -> false; server log showed each cmd+visible state. Client with no server (`NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t1-noserver`) -> clear connect error, exit 1.
- Notes: no QML, no buffer-key/flush timeout, no search/launch/command IPC (out of scope). Socket is removed only by stale-probe on next start / not on SIGKILL; same local-socket limitation as Python.
