# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-ux-t1/searchbar-slot`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- UX follow-up scope only: smallest possible Rust GUI support for plugin-provided searchbar QML slot. Added GUI FFI/backend resolution of `uiSlots.<slot>` from plugin manifest + plugin dir (`neoscope_gui_ui_slot_json`, wired `GuiBackend::uiSlotForResult`). QML loader already existed in `src/ui/Main.qml`; no QML/src changes made.
- Added google extras searchbar slot asset + manifest `uiSlots.searchbar` metadata so google results can resolve the slot.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/crates/gui/src/ipc_bridge.rs`: added `neoscope_gui_ui_slot_json(plugin, slot)` to resolve manifest `uiSlots` file path from discovered plugin dir (returns file:// source only when file exists).
- `rs/crates/gui/src/gui_backend.cpp`: implemented `uiSlotForResult` to call FFI and return slot source for the selected result/plugin; safe empty fallback on missing/broken slot.
- `extras/google/searchbar.qml`: copied legacy google rainbow searchbar slot for Rust extras plugin.
- `extras/google/plugin.json`: declared `"uiSlots": { "searchbar": "searchbar.qml" }`.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass.
- Manual owner check required (temp runtime/extras): google result shows its searchbar slot visual (rainbow frame) without crash; normal results unaffected. `src/` unchanged.
