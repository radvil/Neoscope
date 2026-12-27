# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t4/slash-command-mode`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass (1/1). Daemon E2E smoke (temp runtime/extras with emoji+google+youtube+calculator, rebuilt neoscope): `/` => no results (no app/google/calculator noise); `/yt lofi` => youtube result only (`Search YouTube for "lofi"`); `/emo smile` and `/emoji smile` => emoji results only; `fire` => app results only; `2+2` => calculator result still works (google no_results fallback also appears when no app match, pre-existing). Code review: manifest `commandPrefixes` added to youtube/emoji; core slash mode now skips apps and skips plugins without `commandPrefixes` (generalized, no hardcoded ids); GUI FFI `commandModeForQuery` resolves prefix/icon/remainder; QML masks prefix/shows plugin icon/searches full prefixed query and exits command mode on backspace-empty/clear/reset/Escape. `src/` changed only by smallest QML change in `src/ui/Main.qml` (P6/P7 exception). 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T04 scope only; no-unit-tests; shared testing policy; smallest QML change noted). Changes listed match diff (`plugins.rs` commandPrefixes field, `ipc.rs` generalized routing, emoji/youtube manifests, GUI FFI/backend commandModeForQuery, `src/ui/Main.qml` command-mode UX).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual GUI check approved ("perfect", relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T04 scope only (slash routing generalization + command-mode UX). No plugin QML searchbar slots beyond prefix/icon behavior, no dangerous /cmd actions. Only `src/ui/Main.qml` touched in src/ (smallest P6/P7 exception).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified core/daemon routing and reviewed GUI/QML code; developer confirmed manual GUI check approved ("perfect"). No code changes since PENDING review.

## Suggestions

- `commandModeForQuery` reloads config and rescans plugin manifests on every keystroke while not in command mode (`Config::load()` + `discover_plugins()`). Acceptable for small local plugin sets, but could be cached if it grows.
- In slash-command mode core queries all plugins declaring `commandPrefixes` (not only the matching one); harmless now because plugins self-filter, but slightly broader than necessary.
- Command mode exits on backspace-when-empty (explicit), but deleting remainder via select-all/delete keeps command mode active while searching the bare prefix (e.g. `/yt `). Matches stated acceptance but UX is a bit two-step.
