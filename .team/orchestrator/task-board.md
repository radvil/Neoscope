# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p2-t1/config-loading`
- **Goal:** P2 task 1 — load `config.json` in `neoscope-core` with the Python app's defaults and bad-value fallbacks (Audit §8, `src/backend/config.py`).
- **Scope:** `rs/crates/core/` (new `paths` + `config` modules; `serde`/`serde_json` deps); `rs/crates/neoscope/` binary prints the loaded config summary as the manual check (base dir from `NEO_SCOPE_DIR`, else `./src` when present, else `.`); `rs/Cargo.lock`.
- **Acceptance criteria:** `cargo run -p neoscope` prints the loaded settings; owner manually checks against temp `NEO_SCOPE_DIR` copies: real `src/config.json` values load, missing file yields defaults, broken JSON yields defaults + warning, invalid field values fall back/clamp as Python does (`bufferTimeoutMs` >= 0, `maxResults` >= 1, `maxVisibleRows` clamped 1..20 or dropped, bad `searchPosition` -> `center`, bad `activeColorscheme` -> `tokyonight`, non-object `plugins` -> `{}`), unknown keys preserved. `cargo fmt --check`/`clippy -D warnings` pass; no unit tests; `src/` untouched.
- **Unit tests:** not required
- **Out of scope:** Colorscheme listing/kdeglobals palette (P2-T02); applying/cycling colorschemes and safe config saving (P2-T03, BUG-04); daemon/CLI beyond the printed summary.

## Backlog

1. P2-T02: colorschemes + kdeglobals palette, range-checked (BUG-10).
2. P2-T03: apply/cycle colorscheme + safe saving separating user settings from defaults (BUG-04).

## Known Flakes

| Test | Failure rate | First seen |
| --- | --- | --- |

## Decisions

| Date | Decision |
| --- | --- |
| 2026-12-27 | No git worktrees in this repo. Simple branch flow: one task branch from `main`, worked in this working tree; the developer pushes and merges. |
| 2026-12-27 | Task board only — `docs/rewrite/Roadmap.md` no longer instructs creating `Tasks.md`. |
| 2026-12-27 | `Audit.md` provenance cites this repository (split from `radvil/dotfiles`, fresh history) instead of the old dotfiles commit. |
| 2026-12-27 | No unit tests in this project. Verification is fmt/clippy plus manual/owner checks; Roadmap test requirements removed. |
| 2026-12-27 | `.gitignore`: `.team/` and `docs/rewrite` unignored (trackable); `.agents/`, `skills-lock.json`, `CLAUDE.md`, `AGENTS.md` remain ignored. Supersedes the earlier local-only decision. |
| 2026-12-27 | Pre-start cleanup: empty branch `p0-t1/setup-docs` deleted, board reset to `none`. Work has not started; it begins only when the developer asks the Orchestrator to re-read the contract. |
| 2026-12-27 | Git remote: decide later. |
| 2026-12-27 | `manifest.jsonc` (and `builds/`) references removed from the Roadmap — stale paths from the old copy; neither exists in this repo. |
| 2026-12-27 | Developer directed this session to act as Orchestrator + Programmer and to commit the setup changes directly to `main` (`8c6f52d`), overriding the one-role-per-session and no-commit-on-main rules for setup. Reviewer remains a separate session; no self-review. |
| 2026-12-27 | P0 split: T01 is the workspace skeleton only (`crates/core`, `crates/neoscope`, `crates/plugin-sdk`). Per-plugin crates `rs/plugins/<id>/` are created with their plugin in P4/P7, not as empty stubs in P0. Crate package names are scoped (`neoscope-core`, `neoscope-plugin-sdk`) to avoid shadowing std `core`; directory names follow the Roadmap. |
| 2026-12-28 | Developer directed this session to merge `p1-t1/bridge-spike` (`9fef599`) to `main` (fast-forward) because the developer was away from the screen — explicit override of the agent-never-merges rule. No push (no remote yet). |
| 2026-12-28 | D-04 decided by P1-T01: CXX-Qt adopted (Qt Bridge fails `image://theme/`; CXX-Qt spike 6/6). Roadmap D-04 row updated. |
| 2026-12-28 | P2 split: T01 config loading, T02 colorschemes/kdeglobals (BUG-10), T03 apply/cycle + safe saving (BUG-04). |
