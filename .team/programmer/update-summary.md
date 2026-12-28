# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p8-t2/theme-apply-side-effects`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P8-T02 scope only: theme-pack activation applies colors (existing) plus optional wallpaper/command and Neovim reload command from theme metadata/config (`nvimReloadCommand`), with **safe dry-run mode** by default for dev/manual checks (no real wallpaper/kapture/nvim changes unless explicitly enabled). Added data-only packs for mapped wallpaper themes (arlecchino, patricia, sophia, swampy). No legacy `plugins/` edits.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/crates/core/src/plugins.rs` + `rs/crates/core/src/palette.rs`: theme-pack discovery now preserves `sideEffects` metadata (alongside wallpaper) in palette extra for data-only packs.
- `rs/plugins/theme/src/main.rs`: on `set-colorscheme`, after safe config apply, plugin plans side effects from theme metadata/config (`sideEffects.wallpaper`, `sideEffects.nvimReload`/`nvimReloadCommand`, config override) and returns intended actions. Default mode is `dry-run` (no commands executed). Real execution only when `NEOSCOPE_THEME_APPLY_SIDEEFFECTS=real` is explicitly set; wallpaper execution is allowlisted to `plasma-apply-wallpaperimage` and nvim reload targets interactive nvim sockets only.
- `extras/theme-arlecchino/plugin.json`, `extras/theme-patricia/plugin.json`, `extras/theme-sophia/plugin.json`, `extras/theme-swampy/plugin.json`: data-only P8 mapped wallpaper theme packs (colors + wallpaper path + nvim reload metadata/options), no executable code.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` pass.
- Safe smoke (temp config, default dry-run, no real side effects): activating `lovi-arlecchino` applied colors (`followSystem=false`, `activeColorscheme=lovi-arlecchino`) and returned planned wallpaper+nvim actions with `mode=dry-run` / applied status `dry-run`; no wallpaper/kapture/nvim commands executed.
- Manual owner check uses dry-run/safe mode only. `src/` unchanged.
