# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t4/slash-command-mode`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T04 scope only: generalized slash-command routing in core (manifest `commandPrefixes`) and added GUI command-mode UX (backend-driven command-mode resolution; smallest QML change for prefix masking/icon). No QML slot work beyond this, no dangerous /cmd actions.
- `src/` unchanged except smallest-possible QML change in `src/ui/Main.qml` allowed by P6/P7 exception; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/crates/core/src/plugins.rs`: added `commandPrefixes` manifest field (`PluginManifest.command_prefixes`) parsed from `plugin.json`.
- `rs/crates/core/src/ipc.rs`: generalized slash-command routing — `/...` queries skip apps and only query plugins declaring `commandPrefixes` (no per-plugin hardcode).
- `extras/youtube/plugin.json`, `extras/emoji/plugin.json`: declared `commandPrefixes` (`/yt `, `/youtube `, `/yt:`, `/youtube:` and `/emoji `, `/emo `, `/emoji:`, `/emo:`).
- `rs/crates/gui/src/ipc_bridge.rs` + `rs/crates/gui/src/gui_backend.{h,cpp}`: added backend-driven `commandModeForQuery(text)` (FFI `neoscope_gui_command_mode_json`) resolving active slash prefix/icon/remainder from discovered plugin manifests.
- `src/ui/Main.qml`: smallest QML change for command mode — entering a known `/cmd<space>` prefix masks prefix (input shows remainder), swaps search icon to plugin icon, searches with full prefixed query; backspace-on-empty/clear/reset/escape exits command mode.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Smoke (core/plugin): `/yt ...` resolves to youtube command mode/icon/remainder; `/emo ...` and `/emoji ...` resolve to emoji; `/` query in daemon search returns no app/google/calculator noise and only command-prefix plugins considered.
- Manual owner check required (temp runtime/extras): `/` shows no app/google/calculator noise; `/yt lofi` after space shows yt icon + input remainder `lofi` and returns youtube results; `/emo smile`/`/emoji smile` same for emoji; normal queries (`fire`, `2+2`) still work.
