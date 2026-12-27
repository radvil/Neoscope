# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t6/window-plugin`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T06 scope only: ported `window` as Rust extra plugin (`rs/plugins/window` + `extras/window/plugin.json` + icon copy) with v4 JSONL init/search/activate/shutdown; `/w` `/win` `/window` (+ space/colon args) triggers; KWin WindowsRunner via busctl Match/Run; graceful/dormant when unavailable; `commandPrefixes` added. No QML slot port.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/window/` (new): Rust plugin crate `neoscope-plugin-window` (bin `window`). v4 JSONL init/search/activate/shutdown. Extracts `/w|/win|/window` queries, lists windows via `busctl --user --json=short call org.kde.KWin /WindowsRunner org.kde.krunner1 Match s <query>`, parses match rows, returns focus results. Enter activates via `busctl ... Run ss <id> ""`. Short in-memory cache (500ms) for repeated queries; graceful empty results when busctl/KWin unavailable.
- `extras/window/plugin.json`: v4 manifest (`exec: "window"`, `showWhen: "always"`, `commandPrefixes` for /w/win/window) + copied `window.svg`.
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/window` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-window`.
- `.gitignore`: ignore built `/extras/*/window` binary.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied window binary.
- Smoke (stdio JSONL, this KDE session): `/w` returned 7 window results (no crash); `/win firefox` returned 0; plain `hello` returned 0. Activate not triggered in smoke (would focus window).
- Manual owner check required (temp runtime/extras, KDE/KWin): `/w` shows windows, Enter focuses selected window; `/win <filter>` filters; no crash when unavailable. `src/` unchanged.
