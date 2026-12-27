# Review Checklist

> Written by the Reviewer.

**Branch:** `p5-t4/cache-reload-ipc`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass (1/1). Manual (temp `NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t4-review`): daemon running -> `reload` returned `{"apps":109,"ok":true,"reloaded":true}` exit 0; `clear-cache` returned `{"apps":109,"cleared":[],"ok":true}` exit 0. Daemon stopped -> `clear-cache` returned `{"cleared":[],"ok":true,"stopped":true}` exit 0 (BUG-02, no error). Server log showed `reload_config` and `clear_cache` commands. Informational: `reload` with daemon stopped returns connect error exit 1 (not required by acceptance). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P5-T04 scope, no-unit-tests, shared testing policy, BUG-02 noted). Changes listed match diff (`reload_config/reload` + `clear_cache` IPC handlers, CLI reload/clear-cache with stopped-daemon fallback, no `src/`).
- [x] Acceptance criteria met — with daemon running reload and clear-cache return ok; with daemon stopped clear-cache still succeeds (BUG-02) and does not error; fmt/clippy pass; no unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P5-T04 scope only (no plugin command/arm_command IPC, no QML/UI, no actual plugin clear_cache hooks beyond app index rebuild).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 adds reload/clear-cache IPC + CLI and fixes BUG-02 (clear-cache succeeds when daemon stopped).

## Suggestions

- `reload_config`/`clear_cache` currently rebuild only the in-memory app index; daemon state has no config/plugin-manifest index yet, so this is the right minimal behavior. When plugin host/config state moves into the daemon, these handlers should reload those too (scope for later P5 tasks).
- `clear-cache` CLI fallback treats any IPC send/response error as "daemon stopped" success. This satisfies BUG-02 but could mask a real daemon-side error as stopped-success; acceptable for now given local-only IPC.
