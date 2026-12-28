# Task Board

> Written by the Orchestrator.

## Active Task

- **Branch:** `p7-t7/audio-plugin`
- **Goal:** P7 task 7 — port `audio` sink switcher plugin as Rust extra plugin (PipeWire/PulseAudio via pactl/wpctl).
- **Scope:** New Rust plugin crate + `extras/audio/plugin.json` implementing v4 JSONL `init/search/activate/shutdown`. Slash triggers `/sink`, `/audio` (and legacy bare forms only if harmless; keep slash prefixes declared for command mode). List sinks via `pactl -f json list sinks` (fallback `wpctl status` parsing), mark default via `pactl get-default-sink`/wpctl state. Enter switches default + moves playing streams (pactl path); Alt+Enter switches default only; mute action if supported by payload/action path. Graceful/dormant when tools missing. No QML slot port.
- **Acceptance criteria:** `cargo fmt --check`/`clippy -D warnings` pass. Manual owner check (temp runtime/extras): `/sink` lists sinks, Enter/Alt+Enter behave safely on selected sink (no dangerous actions), no crash when unavailable. `src/` unchanged; no unit tests.
- **Unit tests:** not required
- **Out of scope:** volume slider UI, non-pactl/wpctl backends, plugin QML slots, theme/commandline/qmlslot-demo, clipboard/color/tmux extras.

### Developer findings (before merge, Round 2 fix)

- **DF-1 (icon):** Use the same icon as legacy audio plugin (legacy: `src/plugins/audio/audio.svg`; ensure Rust extra uses same icon asset/behavior).
- **DF-2 (UX):** On sink switch (activate), hook into KDE notification/OSD shown in middle of screen if lightweight possible (e.g. KDE Plasma OSD service via qdbus/dbus, fallback safe/no-crash when unavailable). Keep it lightweight and non-blocking.
- **Acceptance addendum:** icon matches legacy; sink switch shows middle-screen KDE OSD/notification when available (or degrades silently).

## Backlog

1. P7-T08: theme plugin.
2. P7-T09+: commandline/qmlslot-demo per roadmap; `clipboard`, `color`, `tmux` as extras (optional).
3. UX follow-up: remaining plugin result ranking/noise rules and Rust GUI plugin searchbar-slot support beyond slash-command mode.
4. P8: theme plugin data model / apply wallpaper+neovim reload.
5. P9: switchover (owner approval required).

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
| 2026-12-29 | `clipboard`, `color`, `tmux` are extra (optional) plugins (shipped under `extras/`, not core). Still supported; ported/packaged as extras (owner direction). |
| 2026-12-29 | Safety rule (all roles): when testing `/cmd` or command actions, NEVER trigger dangerous/destructive/warning actions (e.g. `Poweroff`, `Reboot`, shutdown/restart/logout). Safe example allowed: `Lock Screen`. Use dry-run/safe checks for risky commands. |
| 2026-12-29 | Slash-command UX rule (owner-requested): queries starting with `/` ignore non-slash plugins/apps; completing `/cmd<space>` enters command mode (plugin icon shown, prefix masked/cleared, remainder becomes query). |
