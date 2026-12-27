# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p3-t3/launch-app`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P3-T03 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Launch is shell-free (direct `Command` argv), unlike Python's stringly `launch(cmd)`; `Terminal=true` is respected (improvement over Python, which ignored it).

### Changes

- Added `apps::load_entry_from_file` (single `.desktop` loader, no XDG dedup) for manual checks.
- Added `apps::launch_argv` (shell-free argv; `Terminal=true` wraps with terminal emulator via `$TERMINAL` or common fallback; `gnome-terminal/kgx` use `--`, `xdg-terminal-exec` passes command directly, others use `-e`) and `apps::launch_entry` (spawns detached, no shell, new process group).
- Binary gained `--launch-argv <file.desktop>` (dry-run) and `--launch <file.desktop>` (spawn) manual checks. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml` pass.
- Manual (harmless temp `/tmp/opencode/p3t3`): non-terminal `Exec=/usr/bin/touch /tmp/opencode/p3t3/marker` -> `argv=["/usr/bin/touch","/tmp/opencode/p3t3/marker"]`, launched pid reported, marker file created. Terminal=true dry-run with `TERMINAL=/usr/bin/sh` -> `argv=["/usr/bin/sh","-e","/usr/bin/true","--flag"]`; with fake `gnome-terminal` name -> uses `--`; with fake `xdg-terminal-exec` name -> no `-e` (command passed directly). Missing-binary entry -> error exit 1 (`cannot load launchable desktop entry`), no launch.
- No-shell evidence: direct `Command` spawn (no `sh -c`); a semicolon-containing Exec was passed as literal argv tokens to `touch` (no shell interpretation). A stray `INJECTED` file was accidentally created in the repo cwd by that touch-argv artifact and was removed immediately.
- Note: terminal wrapper selection is heuristic (common emulators / `$TERMINAL`); real terminal launch was not executed (only argv dry-run), per "harmless temp entries" constraint.
