# Review Checklist

> Written by the Reviewer.

**Branch:** `p8-t2/theme-apply-side-effects`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-theme` pass (1/1). Safe dry-run smoke (temp `NEO_SCOPE_DIR`/`NEO_SCOPE_USER_PLUGINS_DIR`, extras pointed to repo `extras/`, `NEOSCOPE_THEME_APPLY_SIDEEFFECTS` unset): `/theme lovi` listed 4 mapped packs (lovi-arlecchino/patricia/sophia/swampy). Activating `lovi-arlecchino` returned `ok:true`, `mode=dry-run`, planned wallpaper (`plasma-apply-wallpaperimage` + path) and nvim-reload (`LoviReload arlecchino`) actions, both applied status `dry-run`; config updated to `followSystem=false`, `activeColorscheme=lovi-arlecchino`. No real wallpaper/kapture/nvim commands executed. `git diff --name-only -- src` clean. `src/` unchanged. 0/0 tests.
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P8-T02 scope only; dry-run by default; no real side-effect execution in smoke; no legacy `plugins/` edits; `src/` unchanged). Changes match diff.
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual dry-run check approved (relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P8-T02 scope only. Default dry-run (`NEOSCOPE_THEME_APPLY_SIDEEFFECTS=real` required for real mode). Real-mode guards present (wallpaper allowlisted to `plasma-apply-wallpaperimage`, path must exist, nvim targets interactive sockets only). No legacy `plugins/` edits. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys (pack manifests contain local wallpaper paths, not secrets).

## Findings

- None blocking. Reviewer verified fmt/clippy/build and safe dry-run smoke (colors applied, intended wallpaper+nvim actions returned, no real execution); developer confirmed manual dry-run check approved. No code changes since PENDING review.

## Suggestions

- In real mode, spawned nvim `--remote-expr` / wallpaper commands are not waited/reaped (possible transient zombie processes). Low impact but easy hardening.
- Real-mode nvim reload builds `execute('{detail}')`; detail is derived from local config/manifest templates (not remote input) but single-quote escaping would be safer if templates ever become more flexible.
