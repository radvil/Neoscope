# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-extra-tmux/tmux-plugin`
**Base:** `main`
**Reviewed round:** 2
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run Round 2 (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-tmux` pass (1/1). Safe stdio smoke (search-only; NO attach/switch/kill): `/tmux` listed 2 sessions sorted by recent activity first (NEOSCOPE 2m ago attached, DOTFILES 5m ago); `/mx` same results; `/mx DOT` filtered to DOTFILES; `hello` returned no results. DF-2 confirmed by payload activity ordering. DF-1 code review: manifest adds bare `/tmux`,`/mx` commandPrefixes; GUI bridge `command_mode_for_query` now activates on exact prefix match as well as space/colon arg prefixes (safe generalization). Round 1 evidence still valid: unavailable-tmux fake-path smoke returned empty list/no crash; attached-session delete action refused (`handled:false`). `git diff --name-only -- src` clean. `src/` unchanged. 0/0 tests.
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7 extra tmux scope + DF fixes only; no-unit-tests; shared testing policy; `src/` unchanged). Changes match diff (`rs/plugins/tmux` incl. activity_epoch sort, `extras/tmux/plugin.json` bare prefixes, `rs/crates/gui/src/ipc_bridge.rs` exact-prefix command-mode match, workspace/lock/dev-script/.gitignore).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). No code changes since Round 2 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7 extra tmux scope only. No QML slot port. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified DF-1/DF-2 (fmt/clippy/build, search/filter/ordering smoke, code review of GUI exact-prefix match); developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- `tmux` commands use no explicit timeout (same non-blocking hardening note as other plugins).
- `delete_session` refuses attached sessions when visible via `list-clients`; if `list-clients` fails unexpectedly it falls through to `kill-session` (edge case).
