# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p4-t2/plugin-manifest-discovery`
**Round:** 2

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P4-T02 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Discovery follows owner-confirmed layout: bundled `./extras/`, user `~/.config/neoscope/plugins/` (user overrides same id), `plugins.<id>.enabled` config override wins.

### Changes

- Added `neoscope-core::plugins` module: `discover_plugins`/`discover_plugins_from` scan bundled extras then user plugins (sorted, `plugin.json` per child dir), validate manifest (`id` matches dir, `api==4`, required/common fields with defaults, `exec` optional), apply `plugins.<id>.enabled` config override (Python-truthy semantics), skip invalid/incompatible/disabled plugins with warnings (no panic). Exposed `PluginManifest`/`DiscoveredPlugin`/`PluginSource`/`PLUGIN_API`.
- Added path helpers `paths::extras_dir()` and `paths::user_plugins_dir()` with `NEO_SCOPE_EXTRAS_DIR` / `NEO_SCOPE_USER_PLUGINS_DIR` env overrides for manual temp-tree checks.
- Binary gained `--list-plugins` (prints discovered plugins: id/name/version/api/source/manifest_enabled/exec/dir). No changes to `src/`.
- Round 2 fix (review finding): a valid manifest is authoritative for its id; when it is effectively disabled, remove any prior same-id bundled entry before continuing (so a disabled user override hides a bundled plugin).

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml` pass.
- Round 2 repro (reviewer case): bundled `todisable` enabled + user `todisable` disabled, no config override -> `plugins=0` (bundled no longer leaks through).
- Round 1 manual checks still hold on temp extras+user tree: `plugins=2` — user `calc` overrides bundled; manifest-disabled `disabled` included because config enables it; config-disabled `onlyuser` excluded. Warnings+skip for bad JSON, wrong id, unsupported api 3. Real machine: legacy api v1 user theme plugins warned/skipped, `plugins=0`, no crash.
- Note: listed output shows `manifest_enabled` (manifest field); listing itself means effective-enabled after config override. `NEO_SCOPE_EXTRAS_DIR` / `NEO_SCOPE_USER_PLUGINS_DIR` overrides are dev/manual-check conveniences.
