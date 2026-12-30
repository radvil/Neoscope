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
    {"type": "set_theme", "name": "lovi-sophia"}
  ]
}
```

Supported effect variants:

- `{"type": "clear_cache"}` — Clears all plugin caches and reloads desktop applications.
- `{"type": "set_theme", "name": "<colorscheme>"}` — Persists `followSystem = false` and `activeColorscheme = "<colorscheme>"` in user config, then reloads daemon config.
- `{"type": "set_theme", "follow_system": true}` — Persists `followSystem = true` in user config, then reloads daemon config.

> [!IMPORTANT]
> Core executes `effects` **after** releasing the plugin's execution gate.
> Plugins must never call back into the daemon socket during `activate`, as that
> will deadlock.
