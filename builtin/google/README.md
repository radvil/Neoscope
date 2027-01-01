# Google Search

Search Google in the default browser. Enter opens a normal window, Alt+Enter opens a private window. Shown when no app matches (set showWhen to "always" to always list it after app results).

## Spec

- **ID:** `google`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `no_results`
- **Executable:** `google` (bundled as `builtin/google/google`)
- **Trigger:** query-based (no slash command prefix)
- **QML slots:** `searchbar` → `searchbar.qml`
- **Options:**
  - `url`: `https://www.google.com/search?q={query}`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/google ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `google` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
