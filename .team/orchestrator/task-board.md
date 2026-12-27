# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p3-t1/desktop-discovery`
- **Goal:** P3 task 1 — index launchable apps from XDG `.desktop` files with corrected precedence/dedup semantics (fixes BUG-05/06/07/08; mirrors `src/backend/apps.py` shape, not its bugs).
- **Scope:** `rs/crates/core/` (new `apps` module: XDG dir precedence user-first then `XDG_DATA_DIRS` order, recursive scan, desktop-ID dedup where `NoDisplay`/`Hidden` entries hide lower-precedence files, `TryExec`/Exec-binary existence checks, Exec token cleaning); binary prints `apps=<count>` and gains `--list-apps` manual check.
- **Acceptance criteria:** Owner manually checks with temp `XDG_DATA_HOME`/`XDG_DATA_DIRS` trees: user entry overrides system entry with same desktop ID; user `NoDisplay=true` hides the system entry; same-name/different-ID apps both listed; earlier `XDG_DATA_DIRS` entry wins; `Hidden=true`, missing `TryExec` binary, and non-`Application` types are excluded; `Terminal=true` is recorded on the entry. Real dirs list without crashing. `cargo fmt --check`/`clippy -D warnings` pass; no unit tests; `src/` untouched.
- **Unit tests:** not required
- **Out of scope:** Search ranking (P3-T02); launching apps (P3-T03); localized `Name[xx]` selection; icon resolution (P6).

## Backlog

1. P3-T02: app search ranking (name starts-with > name contains > command contains).
2. P3-T03: launch apps without a shell (respect `Terminal`); manual check only against harmless temp entries.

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
| 2026-12-28 | Developer said "Approved, pls continue" for P2-T01; this session committed (`6605961`) and merged to `main` fast-forward under the standing in-session merge allowance, then started P2-T02. |
