# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t8/theme-plugin`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T08 scope only: ported `theme` as Rust extra plugin (`rs/plugins/theme` + `extras/theme/plugin.json`) with v4 JSONL init/search/activate/shutdown. Slash triggers `/theme`/`/themes` (+ filter) with `commandPrefixes`; lists Follow system option + builtin colorschemes from Rust core; Enter applies follow-system or selected colorscheme by writing user config safely/atomically via core (`load_user_map`/`save_user_map`). No wallpaper/neovim reload/apply-theme-files. No QML slot port.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/theme/` (new): Rust plugin crate `neoscope-plugin-theme` (bin `theme`). v4 JSONL init/search/activate/shutdown. Extracts `/theme|/themes` queries, lists "Follow system colors (kdeglobals)" + builtin colorschemes from `neoscope_core::palette::load_builtin_themes`/`paths::schemes_dir()`, marks active based on loaded config. Activate writes config atomically (followSystem true, or followSystem false + activeColorscheme=<key>) via core config helpers; validates colorscheme against builtins.
- `extras/theme/plugin.json`: v4 manifest (`exec: "theme"`, `showWhen: "always"`, `commandPrefixes` for /theme,/themes, icon `preferences-desktop-color` matching legacy manifest; no svg in legacy plugin).
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/theme` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-theme`.
- `.gitignore`: ignore built `/extras/*/theme` binary.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied theme binary.
- Safe smoke (temp `NEO_SCOPE_DIR` with copied colorschemes/config, no real config touched): `/theme` listed follow-system + builtins; `/theme tokyo` filtered to `tokyonight`; activate `set-colorscheme catppuccin` then `follow-system` updated temp config atomically as expected (`followSystem`/`activeColorscheme`).
- Manual owner check required (temp runtime/extras, temp config dir): `/theme` lists options, Enter on colorscheme/follow-system updates config safely; no crash. `src/` unchanged.
