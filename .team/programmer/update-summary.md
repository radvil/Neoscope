# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t1/google-plugin`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T01 scope only: ported `google` as Rust extra plugin (`rs/plugins/google` + `extras/google/plugin.json` + icon copy) with v4 JSONL init/search/activate/shutdown; search + activate + private mode (Alt/secondary). No QML slot port, no youtube/clipboard/color/tmux work.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/google/` (new): Rust plugin crate `neoscope-plugin-google` (bin `google`). Implements v4 JSONL `init/search/activate/shutdown`; returns "Search Google for ..." result (`showWhen` remains manifest-driven: `no_results`); activate builds URL from options template (`{query}` URL-encoded, quote_plus style) and opens via resolved browser argv (BROWSER env / xdg-settings default desktop Exec, fallback xdg-open). Secondary=true adds private flag for Firefox/Chromium-family browsers (best-effort, same mapping as Python). Supports `NEOSCOPE_PLUGIN_DRY_RUN=1` to skip real browser launch and return resolved argv/url for safe manual verification.
- `extras/google/plugin.json`: v4 manifest (`exec: "google"`, `showWhen: "no_results"`, url option) + copied `google.svg` icon.
- `rs/Cargo.toml`: added `plugins/google` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-google`.
- `.gitignore`: ignore built `/extras/*/google` binary (same as calculator).

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Safe smoke (no real browser launch): `printf '{"id":1,"method":"init","params":{"pluginDir":"/tmp","config":{},"options":{"url":"https://www.google.com/search?q={query}"}}}\n{"id":2,"method":"search","params":{"query":"rust programming","config":{},"options":{},"commands":[]}}\n{"id":3,"method":"activate","params":{"payload":{"query":"rust programming"},"secondary":false}}\n{"id":4,"method":"activate","params":{"payload":{"query":"rust programming"},"secondary":true}}\n{"id":5,"method":"shutdown","params":{}}\n' | NEOSCOPE_PLUGIN_DRY_RUN=1 ./extras/google/google` -> search returns `Search Google for "rust programming"`; activate normal argv ended with `https://www.google.com/search?q=rust+programming`; secondary added `--incognito` for detected Brave browser.
- Manual owner check required (temp runtime/extras): plugin returns "Search Google for ..." result; activate URL/argv logic verified by safe dry-run/log/manual method. `src/` unchanged.
- Orchestrator-owned planning docs already modified on this branch (task board/history/roadmap note) — left untouched; include in task commit as appropriate when approved.
