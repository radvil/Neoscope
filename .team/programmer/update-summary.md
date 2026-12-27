# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p4-t4/calculator-plugin`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P4-T04 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Plugin uses v4 JSONL protocol via `neoscope-plugin-sdk`; no shell/eval.

### Changes

- Added `rs/plugins/calculator/` workspace member (`neoscope-plugin-calculator`, bin `calculator`): JSONL plugin handling `init`/`search`/`shutdown`; safe whitelist expression evaluator (numbers, +/-/*//%/^, parens, unary ops, common functions/constants) with explicit `=`/`calc ` trigger and implicit math-expression trigger.
- Added bundled extra manifest `extras/calculator/plugin.json` (`api:4`, `exec: "calculator"`).
- Wired workspace member in `rs/Cargo.toml`. No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-calculator` pass.
- Manual host check (temp extras dir containing plugin.json + built `calculator` binary): `--plugin-search calculator "2+2"` -> `= 4`; `sqrt(16)` -> `4`; `10%3` -> `1`; `2^8` -> `256`; `=42` -> `42`; `calc 3*3` -> `9`; `hello` -> no items; `42` -> no items. All through JSONL host init/search/shutdown.
- Out of scope/not done: clipboard activate action wiring (P7/P5), build/copy script (P4-T05), full Audit edge-case parity beyond core cases.
