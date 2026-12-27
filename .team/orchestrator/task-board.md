# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p4-t5/plugin-dev-script`
- **Goal:** P4 task 5 — add a dev script that builds plugin binaries and copies them (and manifest assets) into `./extras/` for local testing; optionally links/copies extras into `~/.config/neoscope/plugins/`.
- **Scope:** `scripts/` (or `rs/`-adjacent) script (fish/sh) that builds workspace plugin crates, copies built executables into matching `extras/<id>/`, and can optionally install/symlink into `~/.config/neoscope/plugins/` for dev testing (per decision). Keep safe (no sudo, no deletes outside target dirs).
- **Acceptance criteria:** Manual run builds calculator plugin and places executable at `extras/calculator/calculator` (matching manifest exec); `--plugin-search calculator "2+2"` works against `./extras` without manual copying. Optional dev-link mode documented. No unit tests; `src/` untouched.
- **Unit tests:** not required
- **Out of scope:** Release packaging (P9); CI; plugin host restart policy; non-calculator plugins.

## Backlog

1. P5-T01: daemon IPC/CLI command surface (detailed when started).
2. P5-T02: daemon/plugin host integration.
3. P6: connect QML screen.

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
| 2026-12-28 | Packaging/layout adjustment (owner-confirmed): repo-root `plugins/` (currently theme-* extras) is legacy and stays untouched until P9 cleanup; new shipped optional plugins for the Rust version live under `./extras/` (not `./plugins/`). User override dir remains `~/.config/neoscope/plugins/`. For dev testing, new `./extras` may be linked/copied into `~/.config/neoscope/plugins/`. `rs/plugins/<id>/` remains Rust plugin crate source, distinct from shipped runtime plugin folders. |
