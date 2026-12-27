# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p0-t1/workspace-skeleton`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P0-T01 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/run checks are permitted; the Reviewer still decides approval (separate session — this session does not self-review).

### Changes

- Created the `rs/` Cargo workspace (P0-T01): `crates/core` (`neoscope-core`), `crates/neoscope` (binary, depends on core + plugin-sdk, prints skeleton banner), `crates/plugin-sdk` (`neoscope-plugin-sdk`, `API_VERSION = 4`); `rs/Cargo.lock`; `rs/.gitignore` (`/target`). No changes to `src/` or `plugins/`.
- Correctly scoped package names to avoid shadowing std `core`; directory names follow the Roadmap.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` passes; `cargo clippy --workspace -- -D warnings` passes; `cargo run -p neoscope` prints `neoscope (Rust rewrite) - workspace skeleton, plugin api 4`.
- Per-plugin crates `rs/plugins/<id>/` deliberately deferred to P4/P7 (task board decision) — please confirm this split is acceptable.
- Setup was committed directly to `main` (`8c6f52d`) on the developer's instruction before this task started; this task is uncommitted pending review.
