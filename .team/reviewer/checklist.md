# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t10/qmlslot-demo-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-qmlslot-demo` pass (1/1), `./scripts/dev-plugins.sh` pass (built/copied all plugin binaries incl. qmlslot-demo). Direct stdio smoke: manifest `enabled` is `false`, `commandPrefixes` present; `/slotdemo hello` => demo result with payload `{"text":"hello"}`; `/slotdemo` => default payload `{"text":"hello from qml slot"}`; `hello` => no result; activate => `ok:true`. `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, new `rs/plugins/qmlslot-demo/{Cargo.toml,src/main.rs}`, `extras/qmlslot-demo/{plugin.json,detail.qml,row.qml,searchbar.qml}` (QML files hash-match legacy `src/plugins/qmlslot-demo/*`); `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T10 scope only; no-unit-tests; shared testing policy; `src/` unchanged). Changes listed match diff (`rs/plugins/qmlslot-demo` plugin, manifest/icon/slot qml files, workspace/lock/dev-script/.gitignore).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T10 scope only. Plugin disabled by default; no Rust GUI QML-slot rendering implemented (explicitly noted in manifest description). `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build/smoke; developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- None.
