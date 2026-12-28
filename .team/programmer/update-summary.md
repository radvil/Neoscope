# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t7/audio-plugin`
**Round:** 2

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T07 scope only (Round 2 DF fixes): keep audio plugin scope; confirm legacy icon parity; add lightweight non-blocking KDE OSD hook on sink switch (silent fallback). No QML slot port.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/audio/` (new): Rust plugin crate `neoscope-plugin-audio` (bin `audio`). v4 JSONL init/search/activate/shutdown/action. Slash/bare trigger extraction (`/sink`, `/audio`, legacy bare forms). Lists sinks via `pactl -f json list sinks` (fallback `pactl list short sinks`, then `wpctl status` parsing), marks default via `pactl get-default-sink`/wpctl state. Enter switches default + moves playing sink-inputs (pactl); Alt+Enter switches default only; `mute` action toggles mute (pactl/wpctl). 500ms in-memory cache; graceful when tools missing.
- `extras/audio/plugin.json`: v4 manifest (`exec: "audio"`, `showWhen: "always"`, `commandPrefixes` for /sink,/audio, keybinding mute Ctrl+D) + copied `audio.svg`.
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/audio` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-audio`.
- `.gitignore`: ignore built `/extras/*/audio` binary.

### Round 2 fixes (Developer Findings)

- DF-1: confirmed `extras/audio/audio.svg` is identical to legacy `src/plugins/audio/audio.svg` (same sha256).
- DF-2: on successful sink switch, plugin fires a lightweight non-blocking KDE Plasma OSD call (`qdbus6`/`qdbus` `org.kde.plasmashell /org/kde/osdService org.kde.osdService showText audio-volume-high <name>`), silent fallback when unavailable.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied audio binary.
- Smoke (stdio JSONL, this system): `/sink` and `/audio` listed 2 sinks with default marked; `hello` returned 0. Activate/mute not triggered in smoke (real sink switch; avoided).
- Manual owner check required (temp runtime/extras): `/sink` lists sinks, Enter/Alt+Enter behave as expected (real sink switch, not dangerous), middle-screen OSD appears when available. `src/` unchanged.
