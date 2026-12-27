# Review Checklist

> Written by the Reviewer.

**Branch:** `p4-t4/calculator-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-calculator` pass (1/1). Manual host check via `--plugin-search calculator ...` with temp extras dir containing `extras/calculator/plugin.json` + built `calculator` binary (JSONL init/search/shutdown round trip): `2+2` -> `= 4`; `sqrt(16)` -> `4`; `10%3` -> `1`; `2^8` -> `256`; `=42` -> `42`; `calc 3*3` -> `9`; `hello` -> no items; `42` -> no items. Extra sanity (not acceptance-required): `hello-world`/`2/0`/`9^999`/`foo(1)` -> no items (no crash), `(2+3)*4`/`2+2*3` precedence, `calc sqrt(9)` explicit trigger. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P4-T04 scope, no-unit-tests, shared testing policy, v4 JSONL via plugin-sdk, no shell/eval). Changes listed match diff (`rs/plugins/calculator` workspace member/bin, `extras/calculator/plugin.json`, workspace/Cargo.lock wiring, no `src/` changes).
- [x] Acceptance criteria met — acceptance cases pass through host protocol as above; fmt/clippy pass; no unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P4-T04 scope only (no clipboard activate action wiring, no build/copy script, no full Audit edge-case parity beyond core cases). No shell/eval; whitelist parser only.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 ports calculator as a v4 JSONL plugin with safe whitelist evaluation and passes the required host/manual cases.

## Suggestions

- `looks_like_math()` treats any `-` as math-like, so strings like `hello-world` take the parse path (they safely return no items). Harmless now; consider tightening the implicit trigger heuristic if false attempts become noisy.
- On malformed JSON decode, the plugin emits a hardcoded `id:0` bad_request response (`rs/plugins/calculator/src/main.rs`); host requests won't match it. Low risk because the host sends valid JSON, but propagating/handling an unknown id more explicitly would be safer.
- `format_number()` casts integer-like values to `i64` (guarded by `abs() < 1e16`); fine for calculator range, but worth noting if larger integer formatting is ever needed.
- Manual owner try-out still recommended (real extras dir / binary placement) per acceptance/workflow.
