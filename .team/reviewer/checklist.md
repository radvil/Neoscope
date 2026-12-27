# Review Checklist

> Written by the Reviewer.

**Branch:** `p6-t1/qml-shell`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Offscreen smoke (Reviewer-run): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` -> only `neoscope-gui: loading /media/data/Projects/Personal/Tools/Neoscope/src/ui/Main.qml` on output, no QML error/warning/failed lines, exited 124 on timeout (process stayed alive). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P6-T01 scope, no-unit-tests, shared testing policy, `src/` unchanged). Changes listed match diff (new `rs/crates/gui` CXX-Qt/Qt6 shell binary, workspace/Cargo.lock wiring, no `src/` changes).
- [x] Owner manual real-display confirmation (acceptance requires it) — Developer/owner confirmed on real display: GUI launched and showed overlay from `src/ui/Main.qml` ("panel works"), no blocking issues reported. Search not working yet is expected (stub/no daemon wiring, out of scope). No code changes since Reviewer PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; scope limited to GUI shell stub (no daemon IPC wiring, no real search/launch results, no config/palette live reload, no plugin QML slot data/action behavior, no Python/UI file changes). `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer static/offscreen checks passed; owner confirmed real-display manual check passed (Round 1).

## Suggestions

- `GuiBackend::cycleColorscheme` uses an unnecessary `const_cast` while the method is non-const (`rs/crates/gui/src/gui_backend.cpp`); harmless, but can be removed.
- `create_gui_backend()` allocates a raw `GuiBackend` with no parent and `setContextProperty` does not take ownership; app-lifetime leak is acceptable for this stub, but consider parenting/ownership before wiring grows.
- Offscreen smoke is only a load/crash smoke; real display confirmation was provided by owner for this round.
