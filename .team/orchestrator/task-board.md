# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p1-t1/bridge-spike`
- **Goal:** P1 task 1 — prove the QML screen connection with a throwaway Qt Bridge for Rust experiment in `rs-spike/` (Roadmap D-04: Qt Bridge first, CXX-Qt only if any item fails).
- **Scope:** `rs-spike/` (Qt Bridge spike) **plus, per Round 2 amendment below,** `rs-spike-cxxqt/` (CXX-Qt spike); spike QML and findings notes in each; read `src/ui/` and plugin `.qml` files as reference. Qt dev packages are an owner action — Programmer asks before any install (Roadmap rule 4).
- **Acceptance criteria:** All six capabilities demonstrated in the spike: (1) QML window shows, (2) QML calls Rust, (3) Rust sends a signal to QML, (4) `image://theme/...` icons resolve, (5) a plugin `.qml` file loads, (6) an object is exposed as `backend`. Owner sees all six work (screen check passes only on owner confirmation). Findings note records the library + version, required Qt version, and any QML changes needed (D-04). If any item fails with Qt Bridge, record the failure evidence; CXX-Qt fallback becomes a follow-up task. `cargo fmt --check`/`clippy -D warnings` pass on spike code; no unit tests; `src/` and `plugins/` untouched.
- **Unit tests:** not required
- **Out of scope:** Integrating either bridge into the `rs/` workspace crates; P2+ settings/colors/apps work; changing production `src/ui/` QML.
- **Round 2 amendment (2026-12-28):** Reviewer returned `CHANGES_REQUESTED` (Round 1): Qt Bridge spike proves 5/6 but cannot provide `image://theme/...`. Developer approved expanding this task to a CXX-Qt spike in `rs-spike-cxxqt/` on the same branch, proving at minimum capability 4 (ideally all six) before the D-04 decision is finalised.

## Backlog

1. P2: settings and colors (`kdeglobals`, colorschemes; fixes BUG-04, BUG-10), detailed once P1 records the D-04 bridge decision.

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
