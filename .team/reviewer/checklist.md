# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-ux-t1/searchbar-slot`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-gui` pass (1/1). Static sanity: `extras/google/searchbar.qml` hash-matches `src/plugins/google/searchbar.qml`; `src/ui/Main.qml` already calls `backend.uiSlotForResult(..., "searchbar")`/`detail` (no QML change needed). `git diff --name-only -- src` clean. 0/0 tests.
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; smallest possible GUI exception scope; `src/` unchanged; no unit tests). Changes match diff (`ipc_bridge.rs` FFI resolver, `gui_backend.cpp` wiring, `extras/google/plugin.json` uiSlots metadata, copied `extras/google/searchbar.qml`).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; smallest possible scope. FFI resolves manifest `uiSlots.<slot>` to existing file only and returns file:// source; C++ returns empty map on missing/invalid source. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/gui build and static wiring; developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- `neoscope_gui_ui_slot_json` reloads config + discovers plugins on every call; fine for now, but if more slots are added consider reusing cached plugin discovery.
