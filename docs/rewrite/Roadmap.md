# Neoscope Roadmap: Python to Rust

> **For:** AI agents and the owner. `Audit.md` holds the facts about today's app. This file holds the plan.
> **Owner:** new to Python, Rust and QML.
> **Location:** this file and `Audit.md` live in `docs/rewrite/`, in the repository at `/media/data/Projects/Personal/Tools/Neoscope` (split from `radvil/dotfiles/neoscope/`). All other paths are relative to the repository root.
> **Old plan:** `docs/roadmap.md`, if present, belongs to the Python version. Do not take tasks from it.

## 1. Rules for agents

1. Read this file, `Audit.md`, then the source files for your task.
2. New Rust code goes in `rs/`. **Do not edit or delete** `src/` or `plugins/` before phase P9. The one exception is `ui/` and plugin `.qml` files in P6 and P7, with the smallest possible change, and the Python app must keep working.
3. **Never run for real** during development or tests: reboot, power off, lock, `cliphist wipe` or delete, `tmux kill-session`, `kapture apply`, wallpaper changes. Use a fake runner in tests.
4. **Ask the owner first** before installing packages, using `sudo`, changing systemd services or shortcuts, or deleting files.
5. **Do not touch the live setup.** Use the socket `neoscope-rs.sock`, the buffer file `neoscope-rs-buffer`, and set `NEO_SCOPE_DIR` to a copy of `src/`.
6. Do not add features from section 6. If something is unclear, record a question and stop that task.
7. A task is done only when its check passes. Show the command and its output. Never mark a screen check as passed yourself.
8. After each task, explain in plain words what changed and how the owner can try it.
9. **Git flow: branches only, no worktrees.** One task per branch, named `p<phase-number>-t<task-number>/short-name` (for example `p2-t3/read-kdeglobals`), created from `main` and worked in this working tree — do not use `git worktree`. Never edit or commit on `main`. The owner pushes and merges; agents never push or merge.

## 2. Decisions

`Assumed` means agents may proceed, and the owner can change it.

| ID | Decision | Status |
| --- | --- | --- |
| D-01 | Agents write the code. The owner reviews and tests the screen. | Confirmed |
| D-02 | Same features as today, plus fixes for the `BUG` items in the Audit. **All** plugins are supported, including themes and `qmlslot-demo`. | Confirmed |
| D-03 | Plugins can be added, removed or replaced without rebuilding the core. | Confirmed |
| D-04 | Keep the QML screen. Qt Bridge for Rust tried first (P1-T01: 5/6, no `image://theme/` provider API) — **CXX-Qt adopted** (P1-T01 Round 2: all six capabilities). | Decided by P1-T01 |
| D-05 | A Cargo workspace: core, program, plugin kit, and one crate per bundled plugin. Threads rather than an async runtime, unless the bridge needs one. | Assumed |
| D-06 | Target is KDE Plasma 6 on Nobara/Fedora. Arch/CachyOS should build but is checked last. | Assumed |
| D-07 | Each code plugin is a separate program that talks to the daemon (section 5). Adding or removing one takes effect with `neoscope reload`. | Assumed |
| D-08 | Old third-party Python plugins will not load in the new app. | Assumed |

## 3. How to make the task list

Tasks come from section 4 and live only on the Orchestrator's task board, `.team/orchestrator/task-board.md` — there is no `Tasks.md`. The board holds one active task at a time; finished tasks move to `.team/orchestrator/history.md`.

- Make tasks small: one change that can be checked on its own.
- Detail only the current phase and the next one. Later phases may change after P1.
- Do phases in order. A phase starts when the one before it passes.
- A screen check is not done until the owner confirms it.

Use this format on the task board:

```markdown
### P2-T03: Read colors from kdeglobals
- **Branch:** `p2-t3/read-kdeglobals`
- **Goal:** parse the three color groups from kdeglobals, fall back to the default palette
- **Scope:** read first: `src/backend/palette.py`; fixes BUG-10
- **Acceptance criteria:** owner confirms the three kdeglobals color groups parse, with fallback to the default palette on missing or broken files
- **Unit tests:** not required
- **Out of scope:** writer/saver for colorschemes (later task)
```

Every code task must also pass `cargo fmt --check` and `cargo clippy -- -D warnings`. **No unit tests** (developer decision, 2026-12-27): verification is fmt/clippy plus the manual and owner checks in each phase — do not add test commands.

## 4. Phases

### P0: Setup

- Owner installs Rust with [rustup](https://rustup.rs) and Qt tools.
  - Nobara/Fedora: `sudo dnf install qt6-qtbase-devel qt6-qtdeclarative-devel gcc-c++`
  - Arch/CachyOS: `sudo pacman -S qt6-base qt6-declarative base-devel`
- Create the workspace in `rs/`:
  - `crates/core` (library), `crates/neoscope` (daemon and CLI), `crates/plugin-sdk` (shared plugin code)
  - `plugins/<id>/` (one crate and `plugin.json` per bundled plugin)

**Check:** `cargo run -p neoscope` succeeds.

### P1: Prove the screen connection (riskiest)

A throwaway experiment in `rs-spike/`. Try [Qt Bridge for Rust](https://doc.qt.io/qtbridge-rust/qtbridge/index.html), a Technology Preview whose API can change. If any item fails, try [CXX-Qt](https://github.com/KDAB/cxx-qt).

It must: show a QML window; call Rust from QML; send a signal from Rust to QML; provide `image://theme/...` icons; load a plugin `.qml` file; expose an object the screen can use as `backend`.

**Check:** owner sees all six work. Record the library, its version, the required Qt version and any QML changes needed under D-04.

### P2: Settings and colors

Config, colorschemes (including `#AARRGGBB`), `kdeglobals`, safe saving (temporary file, then rename). Fixes BUG-04, BUG-10. Crates: `serde`, `serde_json`, `clap`.

**Check:** `cargo run -p neoscope -- list-colorschemes` lists the files in `colorschemes/`. Owner manually checks missing and broken files fall back without crashing.

### P3: Apps

Index `.desktop` files, respect `NoDisplay`, `Hidden`, `TryExec` and `Terminal`, rank (name starts with, name contains, command contains), launch without a shell. Fixes BUG-05 to BUG-08. Suggested crate: `freedesktop-desktop-entry`.

**Check:** owner manually checks sample `.desktop` files. A temporary `search` command finds an installed app.

### P4: Plugin system and calculator

First write `docs/rewrite/plugin-protocol.md` from section 5 and get the owner's approval. Then build plugin discovery, the host that runs plugin programs, `plugin-sdk`, and the calculator as the first plugin. Add a script that copies each built plugin and its files into the development plugin folder. Fixes BUG-03.

**Check:** the calculator rows in Audit section 7 pass through the protocol. Owner manually checks a plugin that crashes, hangs or sends bad data. Adding or removing a plugin folder and reloading needs no core rebuild.

### P5: Daemon and commands

All IPC commands and CLI commands from the Audit, including `buffer-key` and `flush`. `clear-cache` also works when the daemon is stopped. Fixes BUG-01, BUG-02.

The plugin host from P4 runs inside the daemon. Add the IPC commands that plugins need (section 5).

**Check:** owner manually checks, against a daemon on a temporary socket, each command, a silent client, and the buffer timeout.

### P6: Connect the screen

Keep these names:

- **Signals:** `paletteChanged()`, `visibilityChanged(bool)`, `queryInjected(text, submit)`
- **Search and run:** `search`, `launch`, `launchResult`, `keybindingAction`, `activateAction`, `notifyHidden`
- **Colors:** `currentPalette`, `followSystem`, `setFollowSystem`, `activeColorscheme`, `colorschemeNames`, `cycleColorscheme`
- **Layout:** `searchPosition`, `maxVisibleRows`, `layoutHints`, `uiSlotForResult`

Check `kdeglobals` about once a second. Keep slow work off the screen thread (BUG-09).

**Check:** owner opens the overlay, types, launches an app, changes colors, and tries all three search positions.

### P7: Other plugins

One task group per plugin, in this order: google, youtube; emoji; converter; window, audio; theme, commandline; qmlslot-demo (stays off by default). `clipboard`, `color`, and `tmux` are **extra (optional) plugins** (shipped under `extras/`, not built into core) — still supported, but packaged/ported as extras.

- Run other programs with timeouts. `window` can keep using `busctl`.
- `emoji`: the Rust crate `emojis` uses different names from Python. Show the owner examples before choosing.
- `commandline`: keep the two-press confirmation and daemon token.

**Check (each):** owner checks triggers, results and the action. A failing or slow plugin does not crash or stall the daemon.

### P8: Theme plugins

Each `plugins/theme-*` stays a plugin folder, but holds only a `plugin.json` with its colors, and an optional wallpaper path and command. No program is needed. The core applies them. Four themes set a wallpaper: arlecchino, patricia, sophia, swampy. Keep the Neovim reload and the `nvimReloadCommand` setting. Fixes BUG-11.

**Check:** `/theme` lists every theme, and adding or removing a theme folder plus `neoscope reload` updates the list. Owner checks wallpaper and Neovim reload.

### P9: Switch over (owner approval required)

- Build with `cargo build --release` and point `~/.local/bin/neoscope` to it.
- Use the normal socket name, and set where `config.json`, `colorschemes/`, plugin assets and `ui/` are found. They are no longer beside the program.
- Update the service file and README.
- Write down how to go back to Python before switching.

**Check:** owner uses it daily and confirms every command and plugin. Delete Python only after the owner says so.

## 5. Plugin protocol (draft, finalised in P4)

**A plugin is a folder** holding `plugin.json`, its icons and QML files, and, if it has code, a program. Look in the bundled folder, then `~/.config/neoscope/plugins`. A user plugin replaces a bundled one with the same `id`. `plugins.<id>.enabled` in `config.json` wins over the manifest.

**Manifest:** keep today's fields (`id`, `name`, `version`, `enabled`, `description`, `icon`, `searchBarIcon`, `showWhen`, `keybindings`, `options`) and use `"api": 4`. Add as needed: `exec` (program path inside the folder), `uiSlots`, `commands` (`id`, `description`, `dangerous`), `layoutHints`, `themes`.

**Messages:** one JSON object per line on the program's input and output. Logs go to error output. Requests have `id`, `method`, `params`; replies repeat the `id` with `result` or `error`.

| Method | Sends | Returns |
| --- | --- | --- |
| `init` | plugin folder, settings | ready |
| `search` | `query`, plugin settings, command list | results |
| `activate` | `payload`, `secondary` | done |
| `action` | `action`, `payload` | `handled` |
| `command` | `name`, `args` | result |
| `clear_cache` | nothing | `freed_bytes` |
| `shutdown` | nothing | exit |

**Rules:**

- The daemon starts a program when first needed and keeps it running.
- A crash, hang or bad reply affects only that plugin. Restarts are limited.
- A search may take up to 3 s without blocking typing or app results. Drop late or outdated replies. Keep result order as in Audit section 8.
- The screen waits for `action`, so reply `handled` within 1 s and do slow work after replying.
- Plugins reach the daemon through its socket, given in `NEOSCOPE_SOCKET`. Add IPC commands `list_themes`, `set_colorscheme` and `follow_system`. Existing `command`, `arm_command`, `clear_cache` and `hide` stay.
- Plugins run with the owner's full rights. Only install trusted ones.

## 6. Later (not part of this work)

Fuzzy matching, instant file watching (including reload without a command), direct D-Bus calls, async, a plugin sandbox, a `doctor` command.
