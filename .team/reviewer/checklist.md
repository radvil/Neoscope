# Review Checklist

> Written by the Reviewer.

**Branch:** `p5-t3/search-launch-ipc`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass (1/1). Manual (temp `NEO_SCOPE_RUNTIME_DIR=/tmp/opencode/p5t3-review`, daemon on rs socket): daemon logged `indexed apps=109`; `search fire` -> `ok=true` with ranked app rows (Firefox, Firewall; kind=app, payload.exec present); `launch-exec "/usr/bin/touch <tmp>/launched"` -> `{"ok":true,"pid":...}` and marker file created (no shell); empty search -> `ok=true count=0`; empty launch -> clear `missing exec` error. Server log showed search/launch commands. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P5-T03 scope, no-unit-tests, shared testing policy, rs socket only, launch shell-free). Changes listed match diff (`ipc::DaemonState` apps index + search/launch handlers, shell-like split, CLI search/launch-exec, no `src/`).
- [x] Acceptance criteria met — temp runtime dir manual check: daemon running, `search` IPC returned ranked app rows for query; `launch` IPC launched harmless command (no shell) and returned ok+pid; fmt/clippy pass; no unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P5-T03 scope only (apps-only search/launch; no plugin search/command providers, no command/arm_command IPC, no clear-cache stopped-daemon case, no QML/UI). Launch path is shell-free (`Command::new` + argv split).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 adds apps-only search + shell-free launch IPC commands over the rs daemon socket with the required manual behavior.

## Suggestions

- `shell_split_like` in `ipc.rs` duplicates a small parsing concern already present in apps (`split_exec`/desktop parsing has different purpose) — fine now, but consider consolidating if more raw-exec parsing surfaces appear.
- `launch` IPC accepts any local-socket client-provided exec (same local trust model as existing daemon IPC); no new exposure beyond intended design, but worth keeping in mind when socket permissions/remote access are ever considered.
- Daemon indexes apps only at startup; refresh/reindex is out of scope for P5-T03 (future clear-cache/reload work will need to address it).
