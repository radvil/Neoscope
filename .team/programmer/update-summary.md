# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-extra-tmux/tmux-plugin`
**Round:** 2

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7 extra tmux scope only (Round 2 DF fixes): keep tmux plugin scope; ensure `/mx` triggers same as `/tmux` including slash-command mode behavior; sort sessions by most recent activity first. No GUI QML slot port.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/tmux/` (new): Rust plugin crate `neoscope-plugin-tmux` (bin `tmux`). v4 JSONL init/search/activate/action/shutdown. `/tmux`/`/mx` (+ bare aliases) trigger extraction; lists tmux sessions via `tmux list-sessions -F ...` with 500ms cache; Enter switches most-recent attached client or attaches in terminal; Alt+Enter attaches in new terminal; `delete` action kills session but refuses attached sessions. Dormant/empty when tmux/server unavailable.
- `extras/tmux/plugin.json`: v4 manifest (`exec: "tmux"`, `showWhen: "always"`, `commandPrefixes` for /tmux,/mx including bare+space+colon, keybinding delete Ctrl+D) + copied `tmux.svg`.
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/tmux` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-tmux`.
- `.gitignore`: ignore built `/extras/*/tmux` binary.

### Round 2 fixes (Developer Findings)

- DF-1: Added bare `/tmux` and `/mx` commandPrefixes and updated GUI command-mode matching (`rs/crates/gui/src/ipc_bridge.rs`) to activate on exact prefix match as well as space/colon arg prefixes, so `/mx` behaves same as `/tmux` (including slash-command mode).
- DF-2: Sort sessions by most recent activity first (`activity_epoch` desc).

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied tmux binary.
- Safe smoke (search-only, no attach/kill): `/tmux` and `/mx` listed sessions sorted by recent activity (NEOSCOPE/DOTFILES/KAPTURE in this session); non-trigger query returned empty. Did NOT test attach/switch/kill actions.
- Manual owner check required (temp runtime/extras): `/tmux` and `/mx` trigger/list sessions (command mode works), most recent activity first; filter works. Do NOT test kill action on important sessions; attach/switch only if owner chooses. `src/` unchanged.
