# Review Checklist

> Written by the Reviewer.

**Branch:** `p7-t5/converter-plugin`
**Base:** `main`
**Reviewed round:** 1
**Status:** `APPROVED`

Status values: `PENDING`, `CHANGES_REQUESTED`, `APPROVED`.

## Checks

- [x] Non-unit-test verification: commands and counts — Reviewer-run (from `rs/`): `cargo fmt --all -- --check` exit 0 (1/1), `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` exit 0 (1/1), `cargo build --manifest-path rs/Cargo.toml -p neoscope-plugin-converter` pass (1/1), `./scripts/dev-plugins.sh` pass (built/copied calculator + converter + emoji + google + youtube). Direct stdio smoke: `100 km to miles` => `100 km = 62.1371192237 mi`; `72f` => `72 °F = 22.2222222222 °C`; `5 kg` => `5 kg = 11.0231131092 lb`; `100 c to f` => `212 °F`; `1 gb to mb` => `1000 mb`; `60 min to h` => `1 h`; `1 gal to l` => `3.785411784 l`; bare pair `feet to meters` => `1 ft = 0.3048 m`. Activate primary copied value, secondary copied full equation (`ok:true`). Slash query `/100 km to miles` => no result. Currency-shaped queries (`100 USD to IDR`, `50rb IDR to USD`, `$50 to IDR`, `1.000.000 IDR to USD`, `USD to EUR`) returned no crash/no hang (empty when rates not cached; background fetch uses curl/wget with 5s timeout). `git diff`/status inspected: `.gitignore`, `rs/Cargo.toml`, `rs/Cargo.lock`, `scripts/dev-plugins.sh`, new `rs/plugins/converter/{Cargo.toml,src/main.rs}`, `extras/converter/{plugin.json,converter.svg}` (icon hash matches `src/plugins/converter/converter.svg`); `src/` unchanged. 0/0 tests. `PROJECT.md` Verify command is `none`; fmt/clippy/build are task-board acceptance checks (not test-bearing).
- [x] Unit tests: `DISABLED` (config.json `reviewer.unitTests: disabled`)
- [x] Contract Compliance note present and matches the changes — present (Project Contract `none`; P7-T05 scope only; no-unit-tests; shared testing policy; `src/` unchanged). Changes listed match diff (`rs/plugins/converter` v4 JSONL plugin, `extras/converter/plugin.json` + icon, workspace member/lock, `scripts/dev-plugins.sh`, `.gitignore`).
- [x] Owner manual check (acceptance requires it) — Developer confirmed manual check approved (relayed via Orchestrator). No code changes since Round 1 PENDING review.
- [x] Project Contract and project rules followed (code review/static) — `Project Contract: none`; P7-T05 scope only (converter extra plugin, static units + currency parsing/cache, no `/` command prefix, no QML slot). Search reads cache only (background thread fetches rates with curl/wget timeout). No dangerous commands. `src/` unchanged.
- [x] No secrets in the diff — no credentials/tokens/keys.

## Findings

- None blocking. Reviewer verified fmt/clippy/build/smoke; developer confirmed manual check approved. No code changes since PENDING review.

## Suggestions

- `code_token()` accepts only a fixed `COMMON_CODES` allowlist (28 codes), so valid currencies outside the list (e.g. BRL/MXN/RUB) won't parse even if rates contain them. Non-blocking for first port.
- `parse_code_amount_prefix` / `parse_amount_code_prefix` have minor dead/recomputed rest-slicing code; harmless but could be simplified.
- Background rates thread runs forever (process exit cleans up) and retries every 300s on failure; fine for plugin process lifecycle.
