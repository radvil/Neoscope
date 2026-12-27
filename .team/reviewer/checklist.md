# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t6/window-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-window` pass (1/1), `./scripts/dev-plugins.sh` pass (built/copied calculator + converter + emoji + google + window + youtube). Direct stdio smoke (this KDE session, read-only search): `/w` returned 7 window results (no crash); `/window` returned 7; `/win firefox` returned 0; plain `hello` returned 0. Unavailable-busctl smoke (fake busctl exiting 1 on PATH): `/w` returned empty list, activate returned `ok:false`, no crash. `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, new `rs/plugins/window/{Cargo.toml,src/main.rs}`, `extras/window/{plugin.json,window.svg}` (icon hash matches `src/plugins/window/window.svg`); `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T06 scope only; no-unit-tests; shared testing policy; `src/` unchanged). Changes listed match diff (`rs/plugins/window` v4 JSONL plugin, `extras/window/plugin.json` + icon + commandPrefixes, workspace member/lock, `scripts/dev-plugins.sh`, `.gitignore`).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). Reviewer verified read-only search listing and unavailable-busctl graceful behavior, but did not run focus activation intentionally. No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T06 scope only (KWin WindowsRunner via busctl, slash triggers/prefixes, graceful when unavailable). No QML slot port, no non-KDE WM support, no dangerous commands. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build/read-only smoke + unavailable-busctl path; developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- `busctl` `Match`/`Run` calls use no explicit timeout (Python window plugin used `timeout=3`); a stuck busctl could hang the plugin until host timeout. P7 roadmap says "Run other programs with timeouts". Non-blocking hardening.
- `busctl_available()` caches a one-time `busctl --version` probe; if busctl becomes available later in the same process that is fine, but the reverse (becomes unavailable) is also cached. Low impact for plugin lifecycle.
