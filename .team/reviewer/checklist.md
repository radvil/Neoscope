# Review Checklist

> Written by the Reviewer.

**Branch:** `p2-t3/apply-save-colorscheme`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) on temp `NEO_SCOPE_DIR` copy (real `src/colorschemes/` copied, config `{"activeColorscheme":"tokyonight","customKey":42,"plugins":{"emoji":true}}`, kdeglobals override to missing): baseline prints config+effective palette (followSystem default true -> system palette) without rewriting file; `--set-colorscheme solarized-glass` updates only `activeColorscheme` (customKey/plugins preserved, no defaults injected, no `.config-*.tmp` leftovers), effective palette remains system palette because followSystem stayed true; `--set-colorscheme nope` -> error exit 1, file unchanged; `--cycle-colorscheme` -> sets `followSystem:false` + next scheme (`tokyonight`), effective palette switches to scheme colors; second cycle wraps to `catppuccin`; `--cycle-colorscheme -1` wraps back to `tokyonight`; `followSystem:true` with active scheme set -> effective palette stays system/kde default. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P2-T03 scope, no-unit-tests, shared testing policy, mirrors daemon `currentPalette`/`cycleColorscheme` + atomic save, BUG-04 noted). Changes listed match diff (`config` user-map load/save, `palette` effective/cycle helpers, binary commands, binary serde_json dep, no `src/` changes).
- [x] Acceptance criteria met — temp-dir checks confirm: set updates only `activeColorscheme`; unknown name errors without modifying file; cycle wraps and sets `followSystem=false`; effective palette follows followSystem/active scheme/system fallback as Python; no defaults injected / no temp leftovers; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P2-T03 scope only (no daemon IPC/screen slots, no plugin-registered themes, no once-a-second kdeglobals re-read, no clap CLI).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 matches Python `currentPalette`/`cycleColorscheme` semantics on checked cases; BUG-04 fix verified (user-map-only atomic save).

## Suggestions

- `cycle_and_print` exits via `std::process::exit(1)` on save/no-schemes errors while `run()` returns `Result` for other errors — both print `error:` and exit 1, but a single error path would be slightly simpler.
- `--set-colorscheme` intentionally does not change `followSystem` (noted by Programmer; matches separation of concerns). If a user expects "set" to also disable system-follow like cycle does, that would be a future UX decision (not this task).
- Manual owner try-out still recommended on their machine/temp copy (never real `src/config.json`), per acceptance.
