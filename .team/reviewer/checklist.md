# Review Checklist

> Written by the Reviewer.

**Branch:** `p5-t1/ipc-basic`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass (1/1). Manual (temp `NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t1-review`): `neoscope daemon` listened on `neoscope-rs.sock`; `ping` -> `{"name":"neoscope","ok":true,"visible":false}`; `open hello` -> `{"ok":true,"visible":true}`; `toggle` -> `{"ok":true,"visible":false}`; `toggle world` -> `{"ok":true,"visible":true}`; `hide` -> `{"ok":true,"visible":false}`. Server log showed each cmd+visible state (`ping/open/toggle/toggle/hide`). No-server client (`NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t1-review/noserver`) -> clear connect error with path, exit 1. Extra sanity: stale socket file recovered on next start; second daemon on active socket refused with `socket already in use` (exit 1). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P5-T01 scope, no-unit-tests, shared testing policy, separate Rust socket `neoscope-rs.sock`/runtime overrides, no live socket/buffer touched). Changes listed match diff (`core::ipc`, path helpers, CLI wiring, no `src/`).
- [x] Acceptance criteria met — temp runtime dir manual check passes as above (daemon on rs socket, ping ok, open/toggle/hide accepted and observable via server log/state response, no-server clear error); fmt/clippy pass; no unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P5-T01 scope only (no QML window, no buffer-key/flush timeout, no search/launch/command IPC, no plugin host integration, no clear-cache stopped-daemon behavior, no real socket names).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 delivers minimal Unix-socket JSON IPC daemon/client commands over separate `neoscope-rs.sock` with the required manual behavior.

## Suggestions

- Stale-socket probe connects to an active socket then closes; the running daemon logs a harmless `cmd=` unknown-command line (and may log a write warning if the probe already closed). Acceptable for local IPC, but could be avoided later with a dedicated probe/lock strategy if logs matter.
- `send_request`/server have no read-write timeout; a hung local peer could block the client/connection handler. Fine for P5-T01, worth considering when daemon becomes long-lived/UI-connected.
- Invalid JSON currently becomes an empty request -> `unknown cmd:` response (safe, but less explicit than a parse-error response).
