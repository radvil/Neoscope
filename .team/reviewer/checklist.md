# Review Checklist

> Written by the Reviewer.

**Branch:** `p5-t6/daemon-plugin-search`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope -p neoscope-plugin-calculator` pass (1/1). Manual (temp extras with calculator plugin.json + built calculator binary, temp runtime/config dirs, rs socket): daemon logged `indexed apps=109 plugins=1`; `search "2+2"` -> ok count=1 calc result `= 4` (plugin=calculator); `search "fire"` -> ok count=2 app results (Firefox, Firewall), no calc noise; `search "hello"` -> ok count=0. Isolation (bad-exit plugin present, plugins=2): `search "2+2"` still returned calculator `= 4`, daemon still responded to `ping`; server log warned `plugin bad search failed: plugin closed stdout before responding to 'init'`. Isolation (hang plugin present, plugins=2): `search "2+2"` still returned calculator `= 4` after timeout, daemon still responded to `ping`; server log warned `plugin hang search failed: timeout waiting for plugin response to 'init'`. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P5-T06 scope, no-unit-tests, shared testing policy). Changes listed match diff (`ipc::DaemonState` config+plugins, search appends plugin results via JSONL host init/search/shutdown per call, reload reloads config/plugins, serve loads config/plugins, no `src/`).
- [x] Acceptance criteria met — daemon with calculator plugin available returns calculator result for `2+2` and app results remain intact for app queries (`fire`); plugin failure/hang does not crash daemon (bad-exit and hang both isolated with warning, daemon responsive after); `search` with no plugin match still returns app results (`fire`). fmt/clippy pass; no unit tests; `src/` untouched. Note: on this machine no desktop app matches literal `2+2`, so the "app results plus calculator result for `2+2`" combined-in-one-response case was not observable from system apps, but code appends plugin items after app results and both halves were verified.
- [x] Project Contract and project rules followed — `Project Contract: none`; P5-T06 scope only (daemon plugin search integration; no command registry/action activation, no QML/UI, no plugin restart/backoff tuning, no non-calculator plugin ports). Plugin errors isolated with warnings.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 integrates plugin manifest discovery + JSONL plugin search into daemon search with isolation and required manual behavior.

## Suggestions

- Plugin search is synchronous in the single-threaded daemon and spawns init/search/shutdown per plugin per query; a slow (but timeout-bounded) plugin blocks other IPC requests for up to the timeout. Acceptable now; consider async/per-plugin worker or persistent plugin process when UI responsiveness matters.
- `showWhen=no_results` is checked against app-result count only (not accumulated plugin results); fine for current simple case.
- No per-result limit is applied to plugin items (app results are limited); consider enforcing a cap when more plugins are added.
