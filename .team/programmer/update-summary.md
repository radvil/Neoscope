# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p2-t1/config-loading`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P2-T01 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Behaviour mirrors `src/backend/config.py`/`paths.py` (code wins over Audit): defaults, coercion/clamps, warn-and-fallback on bad config.

### Changes

- Added `neoscope-core::paths` (`base_dir` from `NEO_SCOPE_DIR`, else `./src` when it has `config.json`, else `.`; `config_path`) and `neoscope-core::config` (`Config` + `SearchPosition`, `serde_json` dep): defaults and bad-value coercion/clamps mirror `src/backend/config.py` (followSystem truthiness, bufferTimeoutMs >= 0 / maxResults >= 1 with default+warning, maxVisibleRows clamped 1..20 or dropped, bad searchPosition -> center, bad activeColorscheme -> tokyonight, non-object plugins -> {}, unknown keys preserved in `extra`). Missing/broken/non-object config yields defaults with Python-style warnings.
- `neoscope` binary now loads the config and prints the effective settings summary (manual check surface); `rs/Cargo.lock` updated. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` passes; `cargo clippy --workspace -- -D warnings` passes. Manual runs of `cargo run -p neoscope`: real `src/config.json` -> `followSystem=false activeColorscheme=lovi-sophia bufferTimeoutMs=2000 maxResults=12 maxVisibleRows=none searchPosition=center plugins=13 extraKeys=0`; missing file -> defaults, no warning; broken JSON -> defaults + warning; invalid values (`""`, junk int, 0, 99, bad enum, non-object plugins, unknown key) -> `false/tokyonight/2000+warning/1/20/center/0/extraKeys=1`; string int `"1500"` accepted, invalid `maxVisibleRows` dropped with warning. Owner to eyeball the same runs at try-out.
- Deviations to note: none vs Python on the checked cases; production base-dir default (today's `./src` heuristic) is revisited at P9 switch-over.
