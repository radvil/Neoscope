# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p0-t1/workspace-skeleton`
- **Goal:** P0 task 1 — create the Rust workspace skeleton in `rs/` so `cargo run -p neoscope` succeeds.
- **Scope:** `rs/Cargo.toml`; `rs/crates/core/`, `rs/crates/neoscope/`, `rs/crates/plugin-sdk/` (minimal library/binary stubs only); `rs/Cargo.lock`; ignore build output (`rs/target/`).
- **Acceptance criteria:** `cargo run -p neoscope` succeeds and prints a skeleton banner; `cargo fmt --check` and `cargo clippy --workspace -- -D warnings` pass; no changes under `src/` or `plugins/` (Python app untouched); no unit tests added or run.
- **Unit tests:** not required
- **Out of scope:** Per-plugin crates under `rs/plugins/<id>/` (created with each plugin in P4/P7, keeping this task reviewable in one pass); Qt bridge experiment (P1, includes owner Qt-tool install); any daemon/QML/settings behavior.

## Backlog

1. P1: prove the screen connection (`rs-spike/`, Qt Bridge then CXX-Qt), once P0-T01 is merged.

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
