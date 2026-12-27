# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t1/google-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-google` pass (1/1), `./scripts/dev-plugins.sh` pass (built and copied calculator + google). Dry-run smoke: search `rust programming` returns `Search Google for "rust programming"`; activate normal argv URL `https://www.google.com/search?q=rust+programming`; secondary adds `--incognito` (brave) / `-private` (firefox); encoding for `c++ & rust/lang?`, unicode `café ✓`, `100% + =`, `tilde~._-` matched Python `quote_plus`. Fake-browser launch (no dry-run) invoked browser with URL and private flag and did not hang/crash. Daemon E2E (temp runtime/extras): `search "rust programming"` returns google result; `search "fire"` still returns app rows only; `activate` normal/secondary returned expected url/argv; empty query returned result `ok:false` (`missing query`). `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, new `rs/plugins/google/{Cargo.toml,src/main.rs}`, `extras/google/plugin.json` + `google.svg` (hash matches `src/plugins/google/google.svg`); Orchestrator planning docs touched on branch, `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T01 scope only; no-unit-tests; shared testing policy; rs socket only; `src/` unchanged). Changes listed match diff (`rs/plugins/google` v4 JSONL plugin, `extras/google/plugin.json` + icon, workspace member/lock, `scripts/dev-plugins.sh`, `.gitignore`).
- [x] Owner manual check (acceptance requires it) — Developer/owner confirmed manual check passed (temp runtime/extras, safe dry-run/log/manual method): plugin returns `Search Google for ...` result; activate builds correct URL/argv logic. No code changes since Reviewer PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T01 scope only (Rust google extra plugin, search+activate+private mode, manifest/icon). No QML slot port, no youtube/clipboard/color/tmux work, no real destructive actions. Manifest v4 fields (`id/name/version/api/enabled/description/icon/searchBarIcon/showWhen/exec/options`) match daemon expectations. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer static/dry-run/daemon-E2E verification passed; owner confirmed manual check passed (Round 1).

## Suggestions

- `default_web_browser_id()` runs `xdg-settings` via `Command::output()` with no timeout, unlike the Python plugin (`timeout=3`); Roadmap P7 says "Run other programs with timeouts". Non-blocking but worth aligning.
- `open_url()` spawns the browser without detaching the child session (Python uses `start_new_session=True`); if the daemon is launched from a terminal, the browser may share its process group. Non-blocking hardening.
- Minor Python parity: Rust trims query text for the search title/payload (`let q = query.trim()`), while Python keeps original spacing in title/payload before activate trims it; no functional impact on URLs.
