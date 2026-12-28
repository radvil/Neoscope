# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-ux-t2/plugin-ordering`
**Round:** 3

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- UX follow-up scope only: added optional manifest `after` (plugin id) and normal-search plugin ordering. Default (no `after`): apps first (unchanged), then non-slash plugins (no commandPrefixes), then slash-command plugins; stable within groups. `after` moves a plugin's results after target plugin (stable constraint pass). Applied to normal search only; slash-command mode keeps existing filtered behavior/order.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/crates/core/src/plugins.rs`: added manifest field `after` (parsed/trimmed) and `order_for_normal_search()` (stable group ordering + `after` constraint pass). Round 2: prevented cyclic `after` infinite loop. Round 3: keep cycle safety (per-pass moved-set prevents inner oscillation; bounded outer passes prevent hang) but do not break outer loop on blocked cycles so legitimate multi-step `after` chains can settle across passes.
- `rs/crates/core/src/ipc.rs`: normal search uses `order_for_normal_search()`; slash-command mode keeps existing filtered behavior/original order.

### Notes for the Reviewer

- Round 3 fixes chain-resolution regression while keeping cycle safety (no hang; cycles ignored safely, chains like C after B, B after A resolve).
- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Manual owner check required (temp runtime/extras): normal query shows apps before non-slash plugins (google/calculator/converter) before slash plugins; `after` in manifest changes order as configured. Slash-command mode unchanged. `src/` unchanged.
