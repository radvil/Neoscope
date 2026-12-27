# Review Checklist

> Written by the Reviewer.

**Branch:** `p3-t3/launch-app`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual acceptance runs (shared policy; no tests) with harmless temp `.desktop` entries: non-terminal `Exec=/usr/bin/touch <marker>` launched via `--launch` -> argv printed, pid reported, marker file created; semicolon in Exec (`/usr/bin/touch <path>;echo_bad`) passed as a single literal argv token (file `semi;echo_bad` created, no injected side effect) proving no shell interpretation; terminal dry-runs (`--launch-argv`) show wrapper selection: `$TERMINAL=.../gnome-terminal` and `kgx` use `--`, `xdg-terminal-exec` passes command directly, generic `foot` uses `-e`; missing-binary entry -> error exit 1 (`cannot load launchable desktop entry`), no launch; hidden entry -> error exit 1. 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P3-T03 scope, no-unit-tests, shared testing policy, shell-free direct spawn, Terminal respected). Changes listed match diff (`load_entry_from_file`, `launch_argv`/`launch_entry`/spawn helpers, binary `--launch-argv`/`--launch`, no `src/` changes).
- [x] Acceptance criteria met — non-terminal direct spawn, no-shell literal-argv proof, terminal wrapper argv dry-run, missing/invalid command error, `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P3-T03 scope only (no daemon/UI wiring, no plugin actions, no Desktop Action entries, no %f/%u substitution beyond existing stripping).
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 launches via direct `Command` argv (no shell), with terminal wrapping and detached process group.

## Suggestions

- `launch_entry`/`--launch` drops the spawned `Child` handle without waiting; fine for the CLI (process exits) but daemon/P6 wiring should reap or explicitly detach to avoid zombies in a long-lived process.
- `$TERMINAL` is used only if the binary exists; a non-existent `$TERMINAL` silently falls back to common terminals. Consider a warning later (non-blocking).
- `--launch` computes argv twice (once for printing, once inside `launch_entry`); harmless, could reuse the argv when convenient.
- Manual owner try-out still recommended (harmless temp entry / dry-run only) per acceptance.
