# Review Checklist

> Written by the Reviewer.

**Branch:** `p3-t2/app-ranking`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) with controlled temp XDG tree (`--search-apps fi`): 5 matches in order `Fia, Fig, Finder` (name starts-with, tie by lowercase name), `Wifi Settings` (name contains), `Ztool` (exec contains `fixme`); `--search-apps fi 2` -> first 2 only (limit respected); whitespace query -> `matches=0`; no-match -> `matches=0`; case-insensitive `FI` same ranking. Real dirs: `--search-apps fire 5` -> `Firewall` (starts-with, sensible), no crash. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P3-T02 scope, no-unit-tests, shared testing policy, mirrors `Backend.search` app-ranking). Changes listed match diff (`search_apps` in `core::apps`, binary `--search-apps` command, no `src/` changes).
- [x] Acceptance criteria met — ranking order, tie-break, empty/whitespace handling, limit, and real-dir no-crash all verified as above; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P3-T02 scope only (no plugin search/command listing, no launching, no fuzzy matching, no icon resolution).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 matches Python `Backend.search` app ranking (trim+lowercase query, score 0/1/2 = name starts-with/name contains/exec contains, tie by lowercase name, limit).

## Suggestions

- `search_apps` lowercases names again during sort (also lowercased during scoring); negligible for app counts, could be avoided by carrying the lowered key if this ever grows.
- Manual owner try-out still recommended on their machine/real XDG dirs per acceptance.
