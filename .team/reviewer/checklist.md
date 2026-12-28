# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t7/audio-plugin`
**Base:** `main`
**Reviewed round:** 2
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run Round 2 (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-audio` pass (1/1). Smoke (search only, no activate/mute): `/sink` listed 2 sinks with default marked (same behavior as Round 1). DF-1 confirmed: `extras/audio/audio.svg` and `src/plugins/audio/audio.svg` identical (sha256 `bb7396...e356`). DF-2 code review: on successful activate only, `show_kde_osd()` spawns non-blocking `qdbus6`/`qdbus` `org.kde.plasmashell /org/kde/osdService showText audio-volume-high "Output: <name>"` and reaps child in background thread; silent fallback when unavailable. Round 1 evidence: fmt/clippy/build/dev-plugins.sh pass; `/sink`/`/audio`/bare `sink` listed sinks; `hello` empty; unavailable-tools smoke returned empty/ok:false/handled:false with no crash. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T07 scope + DF fixes only; no-unit-tests; shared testing policy; `src/` unchanged). Changes listed match diff/working tree (`rs/plugins/audio` plugin incl. OSD hook, `extras/audio/plugin.json`+icon, workspace member/lock, `scripts/dev-plugins.sh`, `.gitignore`).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator): OSD/notification works; `/sink` manual check accepted. Icon mismatch was reported but developer explicitly waived it ("skip that stupid icon") and approved. No code changes since Round 2 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T07 scope only. No QML slot port, no volume slider UI, no dangerous actions. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build/smoke and DF-2 OSD code path; developer confirmed manual check approved and explicitly waived icon-mismatch concern ("skip that stupid icon"). No code changes since PENDING review.

## Suggestions

- OSD label uses sink technical `name`/`id` (payload fields) rather than human `title`; functional but less friendly than the UI title.
- `pactl`/`wpctl` commands still have no explicit timeout (same as other plugins; P7 roadmap asks for timeouts).
- Manifest declares `Ctrl+D` mute keybinding but GUI `keybindingAction()` remains stubbed (action method exists).
