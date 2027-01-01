# List Extras Prefixes

Type `/ls` (optionally followed by keywords) to list the command prefixes of installed **extras** plugins, each with its plugin name and short description.

- **Enter** applies the prefix: it puts the prefix into the search field and keeps the overlay open so you can keep typing.
- **Alt+Enter** copies the prefix to the clipboard.

Only non-builtin plugins are listed (extras and user-installed plugins; user copies override bundled extras copies). Disabled plugins are skipped, because the list is built from the plugin manifests and your `config.json` `plugins.<id>.enabled` overrides.

## Spec

- **ID:** `ls`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** builtin executable plugin
- **Show when:** `always`
- **Executable:** `ls`
- **Triggers/command prefixes:** `/ls`
- **Options:**
  - `limit`: `30`
