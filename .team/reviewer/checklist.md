# Review Checklist

> Written by the Reviewer.

**Branch:** `p4-t2/plugin-manifest-discovery`
**Base:** `main`
**Reviewed round:** 2
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run Round 2 (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual repro of Round 1 finding: bundled `todisable` enabled + user `todisable` disabled (no config override) => `plugins=0` for that case (bundled no longer leaks). Round 1 temp-tree cases re-verified: `plugins=2` (`calc` overridden by user source=user, `disabled` manifest-enabled=false but included via config override); config-disabled `onlyuser` excluded; bad JSON / wrong id / unsupported api 3 warned and skipped without blocking others. Real machine (Round 1): legacy `~/.config/neoscope/plugins/theme-*` api v1 warned+skipped, `plugins=0`, no crash. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P4-T02 scope, no-unit-tests, shared testing policy, layout/override notes); Round 2 fix is listed.
- [x] Acceptance criteria met — temp extras+user tree confirms: bundled discovered, user same-id override authoritative (including disabled user override suppressing bundled), `plugins.<id>.enabled` config override wins, invalid JSON/wrong id/unsupported api/disabled skipped with warning/no block. `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P4-T02 scope only (no process host/JSONL/sdk/calculator port/build-copy script/search/activate runtime).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- [x] `rs/crates/core/src/plugins.rs:117-141` (Round 1, resolved Round 2) — disabled user-override manifest previously did not suppress an already-discovered bundled plugin with the same id. Fixed: disabled authoritative manifest now removes prior same-id entry before continuing. Reviewer repro passes.

## Suggestions

- `plugins.rs` defines its own `python_truthy` with a confusing number branch (`as_i64().unwrap_or(1) != 0 || ...`) instead of the simpler/correct form already used in `config.rs` (`n.as_f64().is_some_and(|f| f != 0.0)`). Consider sharing one helper to avoid drift.
- `--list-plugins` prints `manifest_enabled` (manifest field) but the listing itself means "effective-enabled after config override"; consider labeling as `effective_enabled` or printing both to avoid confusion during manual checks.
- Manual owner try-out still recommended (temp extras/user tree) per acceptance.
