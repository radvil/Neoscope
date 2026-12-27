# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p5-t3/search-launch-ipc`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P5-T03 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Uses rs socket only; launch is shell-free.

### Changes

- Extended `neoscope-core::ipc` daemon state with indexed apps and handlers: `search` (query/limit -> ranked app result rows with kind/title/subtitle/icon/payload.exec/terminal) and `launch` (exec string, shell-free split+spawn via core app launcher, returns pid).
- Wired CLI `search <query>` and `launch-exec <exec>` IPC convenience commands. No plugin results/command IPC yet. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass.
- Manual (temp `NEO_SCOPE_RUNTIME_DIR`): daemon indexed 109 apps; `search fire` returned ranked Firefox/Firewall app rows; `launch-exec "/usr/bin/touch <tmp>/launched"` returned ok+pid and marker file was created (no shell). Server log showed search/launch commands.
- Out of scope: plugin search/command providers, command/arm_command IPC, clear-cache stopped-daemon case, QML/UI.
