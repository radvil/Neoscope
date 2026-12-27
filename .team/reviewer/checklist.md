# Review Checklist

> Written by the Reviewer.

**Branch:** `p5-t2/buffer-flush`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual (temp `NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t2-review`, daemon on rs socket): `buffer-key a/b/.` -> versions 1/2/3, buffers `a`/`ab`/`ab.`, visible true, buffer file matched each time; `Backspace` -> version 4 buffer `ab` file `ab`; `Return` -> version 5 buffer `ab` (kept) file `ab`; `flush` -> `{"buffer":"","ok":true,"version":5}` and buffer file cleared; `buffer-key x` -> version 6 buffer `x` visible true; `Escape` -> version 6 buffer `""` visible false file cleared; `ping` -> visible false. Server log showed cmd/visible/version/buffer for each. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P5-T02 scope, no-unit-tests, shared testing policy, rs socket/buffer paths only). Changes listed match diff (`ipc::DaemonState` buffer_key/flush handlers + buffer file write, CLI wiring, no `src/`).
- [x] Acceptance criteria met — temp runtime dir manual check confirms buffer-key a/b/Backspace/Return/Escape produce expected version/buffer/visible responses and buffer file content; flush returns/clears buffered state; no UI. `cargo fmt --check`/`clippy -D warnings` pass; no unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P5-T02 scope only (no QML injection/timeout timer, no search/launch/command IPC, no clear-cache stopped-daemon case, no plugin host integration). Uses rs socket/buffer paths only.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 implements buffer-key/flush IPC state with rs buffer file semantics consistent with the Python daemon for the covered cases.

## Suggestions

- Minor divergence from Python: `Escape` clears+writes the buffer file in Rust (Python returns early before writing), while `hide`/toggle-off clear in-memory buffer but do not rewrite the buffer file (same as Python). Not harmful now; consider making buffer-file persistence consistent when flush/UI wiring lands.
- `flush`/`buffer_key` responses are slightly additive vs Python (`flush` includes `buffer`, `buffer_key` includes `visible`) — harmless for clients that ignore unknown fields.
- `submit_pending` is internal-only (not exposed in responses/log except indirectly). Fine for P5-T02; may want exposure if later debugging needs it.
