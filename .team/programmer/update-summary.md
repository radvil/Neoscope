# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p6-t5/gui-buffer-inject`
**Round:** 2

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P6-T05 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Uses rs socket only. `src/` unchanged.

### Changes

- GUI daemon-state poll now reads `buffer` and, when daemon `version` changes (buffer-key typing), injects `buffer` into QML via `queryInjected(buffer,false)`; seed injection remains for non-buffer open/toggle cases.
- Round 2 fix: do not treat first daemon-visible sync as buffer update when buffer is empty (initial version 0) so `open hello` seed injection works.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope-gui` pass.
- Smoke (offscreen): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` loaded QML with no error/warning/failed lines (exit 124).
- Manual owner check needed (temp runtime): daemon+GUI running, `neoscope buffer-key h`/`i` shows `hi` in GUI; `buffer-key Backspace` updates; `flush` behaves safely.
- Out of scope: real evdev key capture, plugin action/command activation, QML changes.
