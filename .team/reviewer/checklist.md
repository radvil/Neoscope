# Review Checklist

> Written by the Reviewer.

**Branch:** `p8-t1/theme-pack-discovery`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-theme` pass (1/1). Safe smoke (temp `NEO_SCOPE_DIR`/`NEO_SCOPE_EXTRAS_DIR`/`NEO_SCOPE_USER_PLUGINS_DIR`, no real config touched): created data-only theme pack manifest (`api:4`, `themes[]` with `palette` + `wallpaper` metadata including a dummy command string). `/theme testpack` returned `testpack-everforest` with badge `theme-pack` and source subtitle; activate set `activeColorscheme=testpack-everforest`, `followSystem=false`; follow-up search showed badge `active`; config file preserved other keys. No wallpaper/neovim/kapture commands executed (metadata only; no execution path). `git diff --name-only -- src` clean. `git diff` inspected: `rs/crates/core/src/plugins.rs`, `rs/crates/core/src/palette.rs`, `rs/plugins/theme/src/main.rs`, `rs/crates/gui/src/ipc_bridge.rs`, `.team/programmer/update-summary.md`. `src/` unchanged. 0/0 tests.
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P8-T01 scope only; no-unit-tests; shared testing policy; `src/` unchanged; no wallpaper/neovim/kapture execution). Changes match diff.
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P8-T01 scope only. Data-only manifest parsing (`themes` + palette/colors + optional wallpaper metadata) merged into theme registry; no side-effect execution. Legacy `plugins/` untouched. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build and safe temp-dir smoke (discovery + safe apply, no side effects); developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- Data-only theme-pack manifests (no `exec`) will be discovered as plugins by `discover_plugins_from` but are safely skipped by daemon search/activate/action because exec is missing. They may appear in plugin listings/counts as no-exec entries; consider documenting/marking the convention (or a manifest type flag) in a later task if it becomes noisy.
