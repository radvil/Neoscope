# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p4-t5/plugin-dev-script`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P4-T05 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Script is dev convenience only (no sudo, no deletes outside target dirs). `src/` untouched.

### Changes

- Added `scripts/dev-plugins.sh`: builds workspace plugin crates (`neoscope-plugin-calculator`), copies built exec into matching `extras/<id>/` (from manifest `exec`), optional `--install-user` copies extras into `${XDG_CONFIG_HOME:-~/.config}/neoscope/plugins/` (dev-testing link/install path per decision). Supports `--release`.
- Added `.gitignore` rule for built plugin binaries (`/extras/*/calculator`).
- Small host fix discovered during acceptance check: `plugin_host` now canonicalizes relative plugin exec paths before spawn (prevents cwd+relative-path double-join failure when running against `./extras`).

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass.
- Manual: `./scripts/dev-plugins.sh` built calculator and copied `extras/calculator/calculator`; `./rs/target/debug/neoscope --list-plugins` shows bundled calculator from `extras/calculator`; `./rs/target/debug/neoscope --plugin-search calculator "2+2"` returned `= 4` through JSONL host (no manual copy). `--install-user` with temp `XDG_CONFIG_HOME` copied extras to temp config plugins dir.
- Note: script uses `rm -rf` only inside the explicit install target `<config>/neoscope/plugins/<id>` when `--install-user` is passed (optional mode). Binary in extras is gitignored.
