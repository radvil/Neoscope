# Review Checklist

> Written by the Reviewer.

**Branch:** `p2-t1/config-loading`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests): `cargo run -q --manifest-path rs/Cargo.toml -p neoscope` from repo root loads real `src/config.json` -> `followSystem=false activeColorscheme=lovi-sophia bufferTimeoutMs=2000 maxResults=12 maxVisibleRows=none searchPosition=center plugins=13 extraKeys=0` (matches); missing file (`NEO_SCOPE_DIR` empty dir) -> defaults, no warning; broken JSON -> defaults + warning; invalid values (`""` followSystem/colorscheme, junk bufferTimeoutMs, 0 maxResults, 99 maxVisibleRows, bad searchPosition, non-object plugins, unknown key) -> `false/tokyonight/2000+warning/1/20/center/0/extraKeys=1`; string int `"1500"` accepted; invalid `maxVisibleRows` `"nope"` dropped with warning; non-object root -> defaults + warning. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P2-T01 scope, no-unit-tests, shared testing policy, mirrors Python). Core code changes all listed. Minor omission: diff also includes `docs/rewrite/Roadmap.md` D-04 status update and team state files (history/task-board) consistent with recorded decisions — not mentioned in summary, but accurate and non-conflicting.
- [x] Acceptance criteria met — config loads with Python-matching defaults/coercion/clamps/fallbacks; unknown keys preserved (`extra`); real config, missing, broken, invalid, string-int, and non-object cases verified as above; `src/` untouched; no unit tests.
- [x] Project Contract and project rules followed — `Project Contract: none`; P2-T01 scope only (no colorscheme listing/palette, no apply/cycle/safe save, no daemon/CLI beyond summary); base-dir rule matches task board.
- [x] No secrets in the diff — no credentials/tokens/keys; config values are app settings.

## Findings

- None blocking. Round 1 implementation matches `src/backend/config.py` behavior on the checked cases (truthiness, int coercion incl. string/bool/float-truncation, clamps, invalid-enum fallbacks, non-object plugins, unknown-key preservation, missing/broken/non-object file warnings).

## Suggestions

- `docs/rewrite/Roadmap.md` D-04 row update is in the diff but not mentioned in the update summary — include doc/state-file touches in future summaries for completeness.
- `neoscope_core::paths::base_dir()` treats an empty `NEO_SCOPE_DIR` as unset (falls back to `./src` heuristic); Python would use the empty value as cwd. Not a real case, but worth aligning if P9 switch-over revisits env handling.
- Manual owner try-out still recommended (acceptance requires owner confirmation of the printed summary / temp-dir cases on their machine).
