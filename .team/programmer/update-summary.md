# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p2-t3/apply-save-colorscheme`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P2-T03 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Semantics mirror `src/backend/daemon.py` (`currentPalette`, `cycleColorscheme`) and `config.py` atomic save, with the BUG-04 fix: only the user's own keys are written back, defaults are never injected into `config.json`.

### Changes

- `neoscope-core::config`: `load_user_map` (verbatim user keys; existing-but-broken file is an error so saves never clobber it) and `save_user_map` (atomic temp-file + rename in the same directory, temp cleaned up on error; only the given map is written — defaults never injected, BUG-04). `neoscope-core::palette`: `effective_palette` (system when following, else active scheme, else system — mirroring `currentPalette`) and `cycle_colorscheme` (wrapping index over sorted names, unknown current starts at 0 — mirroring `cycleColorscheme`).
- Binary gains manual-check commands `--set-colorscheme <name>` (validates against loaded schemes; unknown name errors without touching the file) and `--cycle-colorscheme [delta]` (sets `followSystem=false` + next scheme), and the palette line now prints the effective palette. Direct `serde_json` dep for the binary crate; `rs/Cargo.lock` updated. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` passes; `cargo clippy --workspace -- -D warnings` passes. Manual runs on a temp `NEO_SCOPE_DIR` copy (schemes copied from `src/colorschemes/`, config `{activeColorscheme:tokyonight, customKey:42, plugins:{emoji}}`): `--set-colorscheme solarized-glass` -> file keeps exactly the original keys with the new active name (no `bufferTimeoutMs`/`maxResults`/`followSystem` injected, no `.config-*.tmp` leftovers); `--cycle-colorscheme` -> `followSystem:false` + `tokyonight`, again -> wraps to `catppuccin`, effective palette switches to scheme colors; `--set-colorscheme nope` -> error exit 1, file unchanged; `followSystem:true` -> palette is the system/kde default. Owner to eyeball the same runs at try-out (never against real `src/config.json`).
- Note: `--set-colorscheme` intentionally does not touch `followSystem` (only cycling does, as in Python's daemon); the printed palette therefore stays system-driven until a cycle or explicit follow change.
