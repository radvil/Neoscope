# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p7-t5/converter-plugin`
**Round:** 1

### Contract Compliance

- Project Contract: `none`; following "Rules for the Programmer" in PROJECT.md (none).
- P7-T05 scope only: ported `converter` as Rust extra plugin (`rs/plugins/converter` + `extras/converter/plugin.json` + icon copy) with v4 JSONL init/search/activate/shutdown. Static unit conversions + currency parsing/rates cache (background fetch, search reads cache only). No `/` command prefix, no QML slot port.
- `src/` unchanged; no unit tests added/run (`reviewer.unitTests: disabled`). Testing policy is `shared` (ran fmt/clippy/build).

### Changes

- `rs/plugins/converter/` (new): Rust plugin crate `neoscope-plugin-converter` (bin `converter`). v4 JSONL init/search/activate/shutdown. Ported static unit conversions (length/mass/volume/data/time/temperature, defaults/bare pairs, temp F/C/K) and currency query parsing (code/symbol forms, rb/ribu/jt/juta/k multipliers, bare pair). Currency rates fetched in background thread (curl/wget, no new deps) with in-memory cache; search reads cache only (no blocking network in search). Enter copies `<value> <unit>`, Alt+Enter copies full equation (safe clipboard wl-copy/xclip/xsel with timeout).
- `extras/converter/plugin.json`: v4 manifest (`exec: "converter"`, `showWhen: "always"`, options defaultCurrency/currency/ratesUrl/refreshSeconds) + copied `converter.svg`.
- `rs/Cargo.toml` / `rs/Cargo.lock`: added `plugins/converter` workspace member.
- `scripts/dev-plugins.sh`: build/copy includes `neoscope-plugin-converter`.
- `.gitignore`: ignore built `/extras/*/converter` binary.

### Notes for the Reviewer

- Verify (from `rs/`): `cargo fmt --all -- --check` pass; `cargo clippy --manifest-path Cargo.toml --workspace -- -D warnings` pass; `scripts/dev-plugins.sh` built/copied converter binary.
- Smoke (stdio JSONL): `100 km to miles` => `100 km = 62.1371192237 mi`; `72f` => `72 °F = 22.2222222222 °C`; `5 kg` => `5 kg = 11.0231131092 lb`; activate primary copied value, secondary copied full equation. Currency query (`100 USD to IDR`) returned no crash (empty when rates not cached); slash query returned no result.
- Manual owner check required (temp runtime/extras): `100 km to miles`, `72f`, `5 kg` show unit conversion results and activate copies value/equation (safe clipboard check); currency query behaves safely (no crash; shows result when rates cached/available). Normal `/` command mode unchanged. `src/` unchanged.
