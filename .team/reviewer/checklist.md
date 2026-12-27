# Review Checklist

> Written by the Reviewer.

**Branch:** `p4-t3/plugin-host-sdk`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) with temp fake JSONL plugin executable (`exec=run`, shebang python): `--list-plugins` discovered plugin; `--plugin-search fake "hello"` -> `init={"ready":true}` and search result items `[{"kind":"test","payload":{"q":"hello"},"subtitle":"fake","title":"echo:hello"}]` (init+search+shutdown round trip). Hanging plugin -> exit 1 `error: timeout waiting for plugin response to 'init'` (no crash). Bad-exit plugin -> exit 1 `error: plugin closed stdout before responding to 'init'` (no crash). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P4-T03 scope, no-unit-tests, shared testing policy, protocol v4 JSONL/no-shell). Changes listed match diff (sdk types/helpers, core host, binary command, deps/lock, no `src/` changes).
- [x] Acceptance criteria met — temp fake plugin proves init+search+shutdown round trip and returned search items; hanging/bad-exit return isolated errors without crashing CLI; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P4-T03 scope only (no calculator port, no build/copy script, no daemon IPC wiring, no activate/action/command methods beyond minimal support, no restart/backoff tuning).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 implements minimal v4 JSONL host/sdk with timeout kill + isolated errors as required.

## Suggestions

- `PluginProcess::call` kills the child on timeout/disconnect but not on JSON/id-mismatch/plugin-error responses; Drop will kill on scope exit, so the CLI case is safe, but an explicit kill on unrecoverable protocol errors would make future reused-host cases safer.
- `search()` arg order is `(query, config, options, commands, timeout)` which is easy to misread; consider naming/structuring params when the API grows (P4-T04+).
- Manual owner try-out still recommended (temp fake plugin) per acceptance.
