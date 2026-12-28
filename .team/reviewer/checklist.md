# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t9/commandline-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-commandline` pass (1/1), `./scripts/dev-plugins.sh` pass (built/copied audio + calculator + commandline + converter + emoji + google + theme + window + youtube). Safe stdio smoke (NO dangerous command executed): `/cmd` listed 6 commands (Reboot/Power Off/Lock Screen marked dangerous; Clear Cache/Switch Dark Mode/Switch Light Mode non-dangerous); `/cmd lock` filtered to Lock Screen. Action confirm on Reboot (confirm=false) => `armed`; search then showed only `Confirm: Reboot?` row with nonce; action confirm with wrong nonce => `refused`; arm file created with TTL/nonce then cleaned. Did NOT send correct-nonce confirm and did NOT execute Reboot/Power Off/Lock Screen. `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, `rs/crates/gui/src/ipc_bridge.rs`, `rs/crates/gui/src/gui_backend.cpp`, new `rs/plugins/commandline/{Cargo.toml,src/main.rs}`, `extras/commandline/{plugin.json,commandline.svg}` (hash matches legacy); `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T09 scope only; no-unit-tests; shared testing policy; no dangerous commands executed during tests). Changes listed match diff (`rs/plugins/commandline` plugin, manifest/icon, GUI keybindingAction FFI/backend, workspace/lock/dev-script/.gitignore).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (safe checks only; no reboot/poweroff executed; relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T09 scope only. Allowlisted argv only (no arbitrary shell), dangerous two-step confirm with temp arm file + TTL + nonce, unknown/foreign commands refused, clear-cache uses daemon IPC, dark/light mode uses allowlisted kapture argv + safe config update. Minimal GUI keybindingAction support added (no QML/src/ changes). `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build and safe arm/confirm/refuse smoke (no dangerous commands executed); developer confirmed manual check approved (safe checks only; no reboot/poweroff executed). No code changes since PENDING review.

## Suggestions

- `execute_default` for switch-dark/light applies theme config only if kapture command succeeds; if kapture missing/fails, command returns refused and config is unchanged (safe, but user gets no partial feedback beyond refused).
- GUI `keybindingAction()` now resolves manifest keybindings generically (good); it rescans config/plugins from disk per call (same pattern as commandModeForQuery).
- Mouse-click activate on a dangerous command arms it and returns ok (GUI may hide) — two-step is preserved, but UX depends on reopen/confirm flow; owner manual check should confirm this feels right.
