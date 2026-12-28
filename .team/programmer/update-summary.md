# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p8-t1/theme-pack-discovery`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P8-T01 scope only: discover data-only theme packs and list them in `/theme` (no side effects). Added Rust manifest schema parsing for `themes` entries (name + palette/colors, optional wallpaper metadata kept as data only) in enabled plugin manifests under extras/user plugin dirs; core merges discovered packs into theme registry; `/theme` plugin lists builtin + discovered packs and can apply pack colors safely via config write. No wallpaper apply, no neovim reload, no kapture. Legacy `plugins/` untouched.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/crates/core/src/plugins.rs`: added `ThemePackTheme` + `discover_theme_packs[_from]()` to parse data-only `themes` entries from enabled plugin manifests (name + `palette`/`colors`, optional `wallpaper` metadata).
- `rs/crates/core/src/palette.rs`: added `load_theme_registry(cfg)` merging builtin schemes with discovered theme packs (pack metadata preserved; no execution).
- `rs/plugins/theme/src/main.rs`: theme plugin now lists/applies from `load_theme_registry` (builtins + discovered packs), shows theme-pack source badge, validates against merged registry.
- `rs/crates/gui/src/ipc_bridge.rs`: minimal support reload of config/theme registry on palette/cycle reads so selected pack themes/config changes are visible without restart (no side effects).
- No legacy `plugins/` changes.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Safe smoke (temp NEO_SCOPE_DIR/EXTRAS/USER dirs, no real config): data-only theme pack manifest (`themes[]` with palette + wallpaper metadata) appeared in `/theme testpack` results; activate set `followSystem=false` and `activeColorscheme=testpack-everforest` atomically. No wallpaper/neovim commands executed.
- Manual owner check required (temp runtime/extras/config): temp data-only theme pack folder appears in `/theme` list after reload/discovery; selecting it applies colors only safely; no wallpaper/neovim commands executed. `src/` unchanged.
