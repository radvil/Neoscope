# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p3-t2/app-ranking`
- **Goal:** P3 task 2 — rank/search indexed apps by query (name starts-with > name contains > command contains), mirroring `Backend.search` app-ranking in `src/backend/daemon.py`.
- **Scope:** `rs/crates/core/src/apps.rs` add `search_apps(apps, query, limit)` (case-insensitive match on trimmed query; empty query -> empty; sort by score then lowercase name; limit); binary gains `--search-apps <query> [limit]` manual check.
- **Acceptance criteria:** Manual check on a temp/controlled app set shows: "fi" ranks name-starts-with before name-contains before exec-contains; tie within same score is by lowercase name; empty/whitespace query returns no results; limit is respected. Real dirs: `--search-apps firefox` (or similar installed app) returns sensible ordered matches without crashing. `cargo fmt --check`/`clippy -D warnings` pass; no unit tests; `src/` untouched.
- **Unit tests:** not required
- **Out of scope:** Plugin search providers / command listing (P4/P5); launching (P3-T03); fuzzy matching; icon resolution (P6).

## Backlog

1. P3-T03: launch apps without a shell (respect `Terminal`); manual check only against harmless temp entries.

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
