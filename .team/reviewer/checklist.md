# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t2/youtube-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-youtube` pass (1/1), `./scripts/dev-plugins.sh` pass (built/copied calculator + google + youtube). Dry-run smoke (BROWSER=/usr/bin/firefox, NEOSCOPE_PLUGIN_DRY_RUN=1): plain `hello` => no result; `/yt rust programming` and `/youtube rust programming` => `Search YouTube for "rust programming"`; `/yt:rust` and `/YT Mixed Case` matched (case-insensitive prefix); `/yt` and `/yt   ` (empty rest) => no result; `/yt   spaced   ` => `spaced`. Activate normal URL `https://www.youtube.com/results?search_query=rust+programming`; secondary added `-private` for firefox (`--incognito` observed in daemon E2E with brave). Empty activate payload => `missing query`. Daemon E2E (temp runtime/extras, youtube plugin only): plain `rust programming` => no result; `/yt rust programming` => youtube result; activate normal/secondary returned expected url/argv; `fire` search still returned app rows only (unaffected). `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, new `rs/plugins/youtube/{Cargo.toml,src/main.rs}`, `extras/youtube/{plugin.json,youtube.svg}` (icon hash matches `src/plugins/youtube/youtube.svg`); Orchestrator planning docs (`.team/orchestrator/task-board.md`, `history.md`) modified on branch, untouched; `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T02 scope only; no-unit-tests; shared testing policy; `src/` unchanged). Changes listed match diff (`rs/plugins/youtube` v4 JSONL plugin, `extras/youtube/plugin.json` + icon, workspace member/lock, `scripts/dev-plugins.sh`, `.gitignore`).
- [x] Owner manual check (acceptance requires it) — Waived by developer instruction ("no need my confirmation, Orchestrator have that task, continue"). Reviewer already verified equivalent safe dry-run/fake-browser and daemon E2E evidence (search result + normal/private URL/argv). No code changes since PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T02 scope only (Rust youtube extra plugin, prefix-triggered search + activate + private mode, manifest/icon). No QML slot port, no emoji/clipboard/color/tmux work, no real destructive actions. Manifest v4 fields match daemon expectations (`showWhen: always`, `exec: youtube`). `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer static/dry-run/daemon-E2E verification passed; developer waived owner manual confirmation and directed Reviewer to continue (Round 1).

## Suggestions

- Same as google plugin: `default_web_browser_id()` runs `xdg-settings` with no timeout (Python used `timeout=3`; Roadmap P7 says "Run other programs with timeouts"), and `open_url()` spawns browser without detaching session (`start_new_session=True` in Python). Non-blocking hardening.
- Minor parity: Rust trims query/rest in title/payload while Python keeps original spacing before activate trims; no functional impact on URLs.
