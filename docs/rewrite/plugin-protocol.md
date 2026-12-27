# Neoscope Plugin Protocol (Draft for P4)

> Status: **draft — owner approval required before P4 code tasks** (Roadmap P4-T01).
> Source: Roadmap section 5 + Audit. This document is the implementation contract for the Rust plugin host/SDK.

## 1. Goals

- Plugins are folders (manifest + assets + optional code). Adding/removing a plugin takes effect after `neoscope reload`; no core rebuild (D-03, D-07).
- A broken/slow plugin must not crash or stall the daemon; it affects only that plugin.
- The Rust core owns discovery, config gating, process lifecycle, timeouts, and validation.

## 2. Compatibility

- Manifest `"api": 4` is the Rust plugin protocol version.
- Old third-party Python plugins will **not** load in the new app (D-08). Python bundled plugins are ported as part of this rewrite.
- Theme-only plugins (P8) may be data-only folders (no executable) as defined in section 4.

## 3. Discovery and precedence

Search locations (in order):
1. Bundled extras directory shipped with Neoscope: `./extras/` (repo/dev layout; installed location equivalent). Repo-root `plugins/` is **legacy Python** and is not used by the Rust version.
2. User plugins directory: `~/.config/neoscope/plugins/` (stays as user override/install dir).

Rules:
- A plugin is a directory containing `plugin.json`.
- If a user plugin has the same `id` as a bundled extra, the **user plugin replaces** the bundled one.
- `plugins.<id>.enabled` in `config.json` wins over the manifest `enabled` field.
- Disabled/incompatible/invalid plugins are skipped with a warning; they never take the daemon down.
- Dev-testing convenience (not a protocol requirement): `./extras/` may be linked/copied into `~/.config/neoscope/plugins/` so the Rust daemon loads them through the normal user-plugin path.

## 4. Plugin folder layout

```text
<plugin-id>/
  plugin.json          # required manifest
  <executable>         # optional code plugin program (path from manifest `exec`)
  icons/ ...           # optional assets
  ui/ ...              # optional QML files referenced by uiSlots
```

`exec` is a path relative to the plugin folder (no shell). The daemon launches it directly.

## 5. Manifest (`plugin.json`)

Required/common fields (kept compatible with today's meaning where possible):

| Field | Type | Notes |
| --- | --- | --- |
| `id` | string | Must match directory name. |
| `name` | string | Display name. |
| `version` | string | Plugin version. |
| `api` | number | Must be `4` for this protocol. |
| `enabled` | bool | Default enabled state; config may override. |
| `description` | string | Human-readable description. |
| `icon` | string | Icon name/path for result rows. |
| `searchBarIcon` | string | Icon for search bar / provider affordance (optional). |
| `showWhen` | string | `always` or `no_results` (same semantics as Audit section 8). |
| `keybindings` | array | Declarative keybindings (same shape as today; validated by core). |
| `options` | object | Plugin-declared option defaults/metadata as used today. |

New/explicit fields:

| Field | Type | Notes |
| --- | --- | --- |
| `exec` | string? | Relative program path for code plugins. Omitted for data-only theme plugins. |
| `uiSlots` | array? | QML UI slot declarations (id/qml/position etc., matching P7/P6 needs). |
| `commands` | array? | Registered commands: `{ "id", "description", "dangerous" }`. |
| `layoutHints` | object? | Layout hints consumed by UI (`kind` mapping as today). |
| `themes` | object/array? | Data-only theme definitions for P8 theme plugins. |

Unknown fields are ignored by the core (forward-compatible) unless they make validation ambiguous; invalid required fields cause the plugin to be skipped.

## 6. Transport and framing

- Code plugins are separate programs (one process per plugin when needed).
- **Requests/responses:** one JSON object per line (JSONL) over the program's **stdin/stdout**.
- **Logs:** plugin writes human-readable/structured logs to **stderr** only. stderr is never parsed as protocol.
- The daemon assigns request `id` values (unique per plugin process) and matches replies by `id`.

## 7. Message envelope

Request (daemon -> plugin):

```json
{"id": 1, "method": "search", "params": {"query": "2+2"}}
```

Success response (plugin -> daemon):

```json
{"id": 1, "result": {"items": []}}
```

Error response (plugin -> daemon):

```json
{"id": 1, "error": {"code": "bad_request", "message": "missing query"}}
```

Rules:
- Every request gets exactly one response with the same `id`.
- Responses must not be sent without a request (no unsolicited events in v4).
- Malformed JSON, unknown top-level shape, wrong id, or non-object payload => protocol error for that request/plugin.

## 8. Methods

### `init`
Params:
```json
{
  "pluginDir": "/abs/path/to/plugin",
  "config": { /* plugins.<id> section */ },
  "options": { /* manifest options */ }
}
```
Result: `{ "ready": true }` (or equivalent object). Called once after process start.

### `search`
Params:
```json
{
  "query": "raw query string",
  "options": { /* manifest options */ },
  "config": { /* plugins.<id> section */ },
  "commands": [ /* registered command metadata for command-listing plugins */ ]
}
```
Result:
```json
{ "items": [ /* result objects */ ] }
```
- `query` is the original (raw/case-preserved) query string.
- Return empty items for no match.
- Search timeout: **3 seconds**. Late/outdated replies are dropped. Timeout/failure affects only this plugin.

### `activate`
Params:
```json
{ "payload": { /* result payload */ }, "secondary": false }
```
Result: `{ "ok": true }` (or action-specific object; core treats missing error as success).

### `action`
Params:
```json
{ "action": "copy", "payload": { /* result payload */ } }
```
Result:
```json
{ "handled": true }
```
- UI waits for `action` acknowledgement; reply within **1 second**.
- Do slow work after replying `handled: true` when possible.

### `command`
Params:
```json
{ "name": "command-id", "args": "optional args string" }
```
Result: command-specific JSON object. Dangerous commands require the normal arm/confirm flow (core/daemon enforces).

### `clear_cache`
Params: `{}`
Result:
```json
{ "freed_bytes": 0 }
```

### `shutdown`
Params: `{}`
Result: `{ "ok": true }` then process exits cleanly.

## 9. Result object shape

Plugins return UI-ready result objects (core validates/normalizes):

```json
{
  "kind": "calc",
  "plugin": "calc",
  "provider": "calc",
  "title": "4",
  "subtitle": "2+2",
  "icon": "",
  "searchBarIcon": "",
  "uiSlot": "",
  "payload": {},
  "actions": []
}
```

Notes:
- `kind` selects layout/renderer (`standard` default; e.g. `calc`, `emoji`, `color`, `converter` as today).
- `payload` is opaque to core and passed back to `activate`/`action`.
- Core drops malformed results; valid results from other plugins still render.

## 10. Process lifecycle and failure handling

- Daemon starts a plugin program lazily (first needed) and keeps it running.
- On crash/hang/bad reply/protocol error: mark request failed, isolate plugin, restart with a limited backoff/restart budget.
- If restart budget is exhausted, plugin stays unavailable until reload/daemon restart (warning logged).
- `shutdown` is attempted on daemon exit/reload; after a grace period the process is killed.

## 11. Daemon access for plugins

- Daemon socket path is provided via environment variable: `NEOSCOPE_SOCKET`.
- Plugins may use existing IPC commands needed by current plugins: `command`, `arm_command`, `clear_cache`, `hide` (and read-only query commands where safe).
- New IPC commands added for plugin needs: `list_themes`, `set_colorscheme`, `follow_system`.
- Plugins must not require shell access to the daemon protocol.

## 12. Security / trust

Plugins run with the user's full privileges. Only install trusted plugins. The core enforces timeouts/validation but does not sandbox plugin code (sandbox is out of scope, section 6).

## 13. Open implementation notes (resolve during P4)

- Exact `uiSlots`/`layoutHints` field schema: mirror current QML/plugin usage during P6/P7 implementation.
- Exact `commands` arg encoding for command plugins (`args` string vs argv array) — keep compatible with current commandline behavior.
- Restart/backoff limits (concrete numbers) — choose safe defaults during P4-T03 and document.
- Whether `init` includes full merged config or only plugin section — default to plugin section + manifest options; expand only if needed.
