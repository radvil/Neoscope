# Neoscope Plugin Protocol (v4)

Plugins are long-lived child processes communicating with the Neoscope daemon over
newline-delimited JSON (`JSONL`) on `stdin` and `stdout`.

## Envelopes

### Request (daemon → plugin)

```json
{"id": 1, "method": "search", "params": {"query": "foo"}}
```

- `id` (`u64`): Unique per plugin process.
- `method` (`string`): Method name.
- `params` (`object`): Method-specific parameters (defaults to `{}`).

### Response (plugin → daemon)

Success:

```json
{"id": 1, "result": {}}
```

Error:

```json
{"id": 1, "error": {"code": "bad_request", "message": "explanation"}}
```

Plugins must echo the request `id` on every response.

## Methods

| Method | Params | Purpose |
|---|---|---|
| `init` | `{"pluginDir": "...", "config": {...}, "options": {...}}` | Initialize plugin state on startup |
| `search` | `{"query": "...", "options": {...}, "config": {...}}` | Return matching result rows |
| `activate` | `{"payload": {...}, "secondary": false}` | Activate a selected row |
| `action` | `{"action": "...", "payload": {...}}` | Run a secondary/custom row action |
| `clear_cache` | `{}` | Clear any plugin-local caches |
| `shutdown` | `{}` | Flush state and exit |

Calls are subject to a 3-second timeout (`plugin_host::DEFAULT_TIMEOUT`). If a
plugin spawns an external command during `activate`, it must start the child
without waiting for it to exit and reap it in the background.

## `activate` Reply Extensions

A plugin may return structured fields in its `activate` `result` object so core
and the GUI can handle confirmation prompts and core side effects generically.

### `confirm`

Request a second activation before running a destructive or irreversible action:

```json
{
  "confirm": {
    "message": "Press Enter again to confirm",
    "payload": {"id": "example"}
  }
}
```

- `message` (`string`): Prompt text displayed to the user.
- `payload` (`any`): Opaque payload passed back to `activate` when confirmed.

### `effects`

Request one or more core side effects to run after `activate` finishes:

```json
{
  "effects": [
    {"type": "clear_cache"},
    {"type": "set_theme", "name": "lovi-sophia"},
    {"type": "set_query", "query": "/ssh"}
  ]
}
```

Supported effect variants:

- `{"type": "clear_cache"}` — Clears all plugin caches and reloads desktop applications.
- `{"type": "set_theme", "name": "<colorscheme|auto>"}` — Persists `colorscheme = "<colorscheme|auto>"` in user config, then reloads daemon config.
- `{"type": "set_query", "query": "<text>"}` — Puts `<text>` (trimmed, non-empty, max 512 chars) into the GUI search field and keeps the overlay open/focused so the user can continue typing (e.g. applying a plugin prefix). Empty queries are rejected.

> [!IMPORTANT]
> Core executes `effects` **after** releasing the plugin's execution gate.
> Plugins must never call back into the daemon socket during `activate`, as that
> will deadlock.

## Options & User Config Overrides

Core computes a single effective `options` object for every plugin before
`init`, `search`, and `clear_cache`:

1. Start with `manifest.options` from `plugin.json` (defaults to `{}`).
2. Shallow-merge `config.plugins.<id>` from `~/.config/neoscope/config.json` over
   the defaults (user keys win).
3. `enabled` is core-controlled metadata and is not merged into `options`.
4. Type mismatches against a declared manifest default warn once and fall back to
   the manifest default; unknown keys warn once (non-fatal).

Plugins should read `params.options` for runtime behavior. `params.config` is
still sent alongside `params.options` for backward compatibility.

## Plugin Prefix Standard

Plugin manifests declare command prefixes via `commandPrefixes` in `plugin.json`.
These are resolved once by core at boot/reload and passed to plugins on each
`search` request (`prefixes`).

- Prefixes are matched case-insensitively, longest-match-first.
- `prefixes` from core are the single source of truth; plugins must not hardcode
  prefix arrays.
- Reserved core namespace prefixes (do not declare these exactly): `/` and `:`.
  Use named prefixes such as `/emo`, `emoji`, `:emo`, `/w`.
- Duplicate prefixes across plugins should be avoided; core reports conflicts.
- Plugins may be overridden via `config.plugins.<id>.commandPrefixes`.
- Optional manifest string `commandPlaceholder` (e.g. `"Search YouTube…"`) sets the
  GUI search input placeholder while one of this plugin's prefixes is active.
  Missing/empty falls back to the core placeholder `Search…`.
