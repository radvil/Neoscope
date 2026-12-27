# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p3-t1/desktop-discovery`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P3-T01 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Semantics follow Audit BUG-05..08 fixes over `src/backend/apps.py` where they conflict: XDG precedence user-first/first-wins, dedup by desktop ID, `NoDisplay`/`Hidden` hide lower entries, `Terminal` recorded.

### Changes

- Added `neoscope-core::apps` (`DesktopEntry` + `load_desktop_apps`/`load_from_dirs`): scans XDG app dirs in precedence order (user `XDG_DATA_HOME/applications`, then each `XDG_DATA_DIRS/applications`, first wins), recursive `.desktop` discovery, desktop-ID dedup (`path relative to apps dir`, `/` -> `-`). A `NoDisplay`/`Hidden` entry reserves the ID so it hides lower-precedence same-ID entries (BUG-05/07); `Hidden` excluded (BUG-07); `Type!=Application`/missing Name or Exec excluded. `TryExec` and Exec binary existence checked (stale TryExec does not shadow). Exec is shlex-split (quote-aware fallback), field codes/Flatpak `@@` markers stripped, leading `env` skipped to locate the binary; `Terminal` recorded (BUG-07). Results sorted by lowercase name.
- Wired `apps` export in `core::lib` and binary `--list-apps` plus default `apps=<count>` summary line. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml` pass.
- Manual (real): default run printed `apps=109` (after palette line), no crash.
- Manual (temp XDG tree, `XDG_DATA_HOME` + `XDG_DATA_DIRS=local:share`): `--list-apps` -> `apps=4` = `one.desktop SameName /bin/true`, `two.desktop SameName /bin/false` (same name, different IDs both listed), `shared.desktop "SharedApp" /bin/echo shared` (local wins over share `SharedApp System`), `userapp.desktop "UserApp" /bin/true icon=user-icon terminal=true`. Excluded as intended: user `NoDisplay=true` hid system `hidden.desktop` same-ID entry, `Hidden=true` entry, `TryExec=/nonexistent/...` stale entry, `Type=Link` entry. (Owner can eyeball the same temp-tree run at try-out.)
- Note: Exec cleaning is a minimal POSIX-like splitter (not full shell parsing); localized `Name[xx]` and icon resolution are out of scope (P6).
