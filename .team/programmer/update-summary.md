# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p3-t2/app-ranking`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows PROJECT.md Rules for the Programmer, Roadmap P3-T02 scope on the task board, and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Ranking semantics mirror `Backend.search` app-ranking in `src/backend/daemon.py` (name starts-with > name contains > exec contains; tie by lowercase name; empty query -> empty; limit).

### Changes

- Added `neoscope_core::apps::search_apps(apps, query, limit)` mirroring `Backend.search` app-ranking: trimmed case-insensitive query; empty/whitespace or `limit==0` -> empty; score 0 name starts-with, 1 name contains, 2 exec contains; sort by score then lowercase name; returns top `limit`.
- Binary gained `--search-apps <query> [limit]` manual check (prints `matches=` + ranked entries). No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml` pass.
- Manual (controlled temp XDG tree): `--search-apps fi` -> `Fia, Fig, Finder` (all starts-with, tie by lowercase name), then `Wifi Settings` (name contains), then `Ztool` (exec contains `fixme`) = 5 matches in expected order. `--search-apps fi 2` -> first 2 only (limit respected). `--search-apps "   "` -> `matches=0`. `--search-apps zzz` -> `matches=0`.
- Manual (real dirs): `--search-apps fire 5` -> `Firefox` then `Firewall` (both starts-with, tie-broken by lowercase name), no crash. Owner can eyeball on their machine.
