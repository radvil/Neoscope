# Programmer's Update Summary

## Instructions

> This section is `READONLY`. Only the developer may update it.

- Record your work under **Recent Changes Summary**.
- The summary covers the whole current task. Add review fixes without discarding earlier work.
- Replace it only when you start a new task.
- Keep it short: the summary becomes the commit description.

## Recent Changes Summary

**Branch:** `p4-t3/plugin-host-sdk`
**Round:** 1

### Contract Compliance

- Project Contract is `none`; work follows Roadmap P4-T03 scope on the task board and the no-unit-tests decision (`reviewer.unitTests` disabled). Testing policy is `shared`, so fmt/clippy/build/run checks are permitted; the Reviewer still decides approval (separate session — no self-review). Protocol follows `docs/rewrite/plugin-protocol.md` (v4 JSONL over stdio, no shell spawn).

### Changes

- `neoscope-plugin-sdk`: added protocol v4 JSONL types/helpers (`Request`/`Response`/`RpcError`, `encode_line`/`decode_line`, `API_VERSION` kept).
- `neoscope-core::plugin_host`: minimal host that spawns plugin `exec` relative to plugin dir (no shell, piped stdio, stderr inherited), sends `init`/`search`/`shutdown` JSONL requests, matches response ids, enforces per-request timeout (kills process on timeout), and returns isolated errors for bad/closed/bad-json/hung plugins.
- Binary gained `--plugin-search <id> <query>` manual check (discovers plugin, spawns host, runs init+search+shutdown, prints result). Workspace deps wired (`serde`/`serde_json`). No changes to `src/`.

### Notes for the Reviewer

- Verification (shared policy, no unit tests run): `cargo fmt --check --all` pass; `cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings` pass; `cargo build --manifest-path rs/Cargo.toml` pass.
- Manual (temp fake plugin, executable python script with JSONL responses): `--list-plugins` shows fake plugin; `--plugin-search fake "hello"` -> `init={"ready":true}` and `result={"items":[{"kind":"test","payload":{"q":"hello"},"subtitle":"fake","title":"echo:hello"}]}` (init+search+shutdown round trip).
- Manual isolation: hanging plugin -> exit 1 `error: timeout waiting for plugin response to 'init'` (no crash); bad-exit plugin -> exit 1 `error: plugin closed stdout before responding to 'init'` (no crash).
- Notes: default timeout is 3s (`DEFAULT_TIMEOUT`); host is minimal (no restart/backoff, no activate/action/command methods yet — out of scope). Exec is resolved relative to plugin dir and launched directly (shebang scripts work via execve, no shell).
