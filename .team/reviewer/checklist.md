# Review Checklist

> Written by the Reviewer.

**Branch:** `p3-t1/desktop-discovery`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) via `cargo run -q --manifest-path rs/Cargo.toml -p neoscope -- --list-apps` with temp `XDG_DATA_HOME`/`XDG_DATA_DIRS=local:share`: `apps=6` showing user-over-system same-ID (`shared.desktop` -> `SharedApp` user wins), user `NoDisplay=true` hiding system same-ID (`hidden.desktop` absent), same-name/different-ID both listed (`one.desktop`/`two.desktop` both `SameName`), earlier `XDG_DATA_DIRS` wins (`localwins.desktop` local over share), `Hidden=true` excluded, missing `TryExec` binary excluded, `Type=Link` excluded, `Terminal=true` recorded (`userapp.desktop`), missing-Type defaulting to Application accepted. Real dirs: default run prints `apps=109`, no crash. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P3-T01 scope, no-unit-tests, shared testing policy, BUG-05..08 semantics over Python). Changes listed match diff (`apps` module, `core::lib` export, binary `--list-apps` + `apps=` count, no `src/` changes).
- [x] Acceptance criteria met — temp XDG tree verifies all named cases (user override, NoDisplay hides system same-ID, same-name/different-ID kept, XDG_DATA_DIRS order, Hidden/TryExec-missing/non-Application excluded, Terminal recorded); real dirs list without crash; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P3-T01 scope only (no ranking, no launching, no localized Name[xx], no icon resolution).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 fixes BUG-05/06/07/08 as specified (desktop-ID dedup, first-wins precedence including user-first, NoDisplay/Hidden hide lower same-ID, Terminal recorded).

## Suggestions

- `binary_exists` for absolute paths checks only `exists()` (not executable bit/file type), matching Python's `Path(token).exists()`; fine for now, but P3-T03 launch work may want to align with the PATH-branch's executable check.
- A higher-precedence entry that fails Name/Exec/binary checks is skipped without reserving the desktop ID (same as Python), which lets a lower-precedence valid same-ID entry surface. This is sensible, but worth keeping in mind as an explicit rule.
- Manual owner try-out still recommended on their machine/real XDG dirs per acceptance.
