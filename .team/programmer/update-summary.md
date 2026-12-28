# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t9/commandline-plugin`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T09 scope only: ported `commandline` as Rust extra plugin (`rs/plugins/commandline` + `extras/commandline/plugin.json` + icon copy) with v4 JSONL init/search/activate/action/shutdown. `/cmd` lists/filters own builtins: Reboot/Power Off/Lock Screen (dangerous two-step confirm, armed state persisted in temp file with TTL), Clear Cache (daemon `clear_cache` IPC), Switch Dark/Light Mode (allowlisted kapture argv + theme config update). Allowlisted argv only, no arbitrary shell. Minimal GUI bridge support added for manifest keybinding action resolution (needed for confirm Enter flow; no QML/slot port). No dangerous commands executed during tests.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/commandline/` (new): Rust plugin crate `neoscope-plugin-commandline` (bin `commandline`). v4 JSONL init/search/activate/action/shutdown. `/cmd` trigger/filter; lists builtins with danger badges. Dangerous commands arm on first confirm (temp arm file, 10s TTL, nonce) and execute only on matching confirm; non-dangerous execute directly. Clear Cache uses daemon IPC `clear_cache`; dark/light mode runs allowlisted kapture argv and updates colorscheme config safely.
- `extras/commandline/plugin.json`: v4 manifest (`exec: "commandline"`, `showWhen: "always"`, `commandPrefixes` for /cmd, keybinding confirm=Return) + copied `commandline.svg`.
- `rs/crates/gui/src/ipc_bridge.rs` + `rs/crates/gui/src/gui_backend.cpp`: minimal FFI/backend support for `keybindingAction` (reads plugin manifest keybindings) so existing QML keybinding path can trigger plugin action/refresh.
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/commandline` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-commandline`.
- `.gitignore`: ignore built `/extras/*/commandline` binary.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied commandline binary.
- Safe smoke (no dangerous command executed): `/cmd` listed 6 commands with danger badges; `/cmd lock` filtered; action confirm on Reboot armed (no execution), search showed confirm row only with nonce, wrong-nonce confirm refused; arm file cleaned. Did NOT confirm/execute Reboot/Power Off/Lock Screen.
- Manual owner check required (temp runtime/extras): `/cmd` lists commands; dangerous commands show confirm/arm flow but DO NOT execute reboot/poweroff; Lock Screen only if owner chooses. Clear Cache can be tested safely. `src/` unchanged.
