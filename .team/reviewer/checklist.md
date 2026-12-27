# Review Checklist

> Written by the Reviewer.

**Branch:** `p4-t5/plugin-dev-script`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --check --all` pass (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass (1/1). Manual (repo root): `./scripts/dev-plugins.sh` built `neoscope-plugin-calculator` and copied `extras/calculator/calculator` (`copied calculator -> extras/calculator/calculator`); binary present+executable and gitignored (`.gitignore:/extras/*/calculator`). With temp config (`NEO_SCOPE_USER_PLUGINS_DIR` empty, `NEO_SCOPE_DIR` temp): `./rs/target/debug/neoscope --list-plugins` showed bundled calculator from `extras/calculator`; `./rs/target/debug/neoscope --plugin-search calculator "2+2"` returned `init={"ready":true}` and result `= 4` via `./extras` (no manual copy). Optional mode: `XDG_CONFIG_HOME=<temp> ./scripts/dev-plugins.sh --install-user` copied extras to `<temp>/neoscope/plugins/calculator/` (plugin.json + executable binary). 0/0 tests. PROJECT.md Verify command is `none`; fmt/clippy are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`, P4-T05 scope, no-unit-tests, shared testing policy, dev script only/no sudo/no deletes outside target dirs, `src/` untouched). Changes listed match diff (`scripts/dev-plugins.sh`, `.gitignore` rule for built extras binary, small `plugin_host` canonicalize fix).
- [x] Acceptance criteria met — script builds calculator and places executable at `extras/calculator/calculator` (matching manifest exec); `--plugin-search calculator "2+2"` works against `./extras` without manual copying; optional dev-link/install mode documented in script header/usage. No unit tests; `src/` untouched.
- [x] Project Contract and project rules followed — `Project Contract: none`; P4-T05 scope. Small disclosed host fix is necessary for the acceptance case (relative `./extras` exec path + child `current_dir` would resolve the program relative to child cwd on Unix; canonicalizing to absolute prevents that double-join). No unrelated feature work.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Round 1 delivers the dev build/copy script and a justified small host path fix; required manual acceptance passes.

## Suggestions

- `--install-user` uses `rm -rf "$dest/$id"` for matching extras ids before copy; this is inside the stated target dir and limited to ids present in `./extras`, but it will replace any local edits in that installed plugin copy. Acceptable for a dev convenience script; consider a note/warning in the header if it grows.
- Script parses manifest `exec` with `sed` (brittle for unusual JSON formatting) and hardcodes the calculator crate build; fine for now, but may want a small manifest-driven loop when more plugins are added.
- `CARGO_ARGS` is unquoted (safe with current `set -u`/empty-string behavior in sh, but easy to trip over later); consider an explicit conditional build command.
- Optional mode is "install/copy" (not symlink) though the task text mentions "links/copies" — script is honest about copy; no action needed.
