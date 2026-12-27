# Review Checklist

> Written by the Reviewer.

**Branch:** `p6-t4/gui-daemon-visibility`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope` pass (1/1). Offscreen smoke (Reviewer-run): `QT_QPA_PLATFORM=offscreen timeout 2 ./rs/target/debug/neoscope-gui` -> only `neoscope-gui: loading .../src/ui/Main.qml` on output, no QML error/warning/failed lines, exited 124 on timeout. Daemon IPC smoke (temp runtime): `state` initially `visible=false seed="" version=0 buffer=""`; after `open hello` state `visible=true seed="hello"`; after `hide` `visible=false seed=""`; `toggle` showed then hid as expected. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P6-T04 scope, no-unit-tests, shared testing policy, rs socket only, `src/` unchanged). Changes listed match diff (`core/ipc` `state` command, GUI daemon-state poll + hide IPC + visibility/seed injection logic, no QML changes).
- [x] Owner manual real-display confirmation (acceptance requires it) — Developer/owner confirmed real-display manual check passed (temp runtime): `open hello` showed GUI with seed, hide/toggle behaved as expected. Earlier "cannot connect to socket" was due daemon not running / TMP not set in that terminal (not a product issue). No code changes since Reviewer PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; scope limited to visibility/open/seed daemon-state wiring. No buffer-key live injection into GUI, no plugin action/command activation, no QML changes. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer static/offscreen/IPC smoke passed; owner confirmed real-display manual check passed (Round 1).

## Suggestions

- Potential reopen flicker race: `notifyHidden()`/launch-success set `m_daemonVisible=false` and send daemon `hide`, but the next poll may still observe daemon `visible=true` (before hide processed) and re-show because the condition treats `!m_daemonVisible` as a show trigger. The stated daemon-driven acceptance path (CLI open/hide/toggle) should still work; worth hardening if flicker appears.
- Polling uses blocking IPC every 250ms on the GUI thread; acceptable for local socket now.
