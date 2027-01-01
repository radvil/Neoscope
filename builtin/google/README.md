# Google Search

Multi-provider web search (Google, Wikipedia, Brave) in the default browser. Enter opens a normal window, Alt+Enter opens a private window. Cycle the active provider with Tab/Shift+Tab or Ctrl+L/Ctrl+H — the search-bar icon follows the selected provider, and Google is always the default on a fresh search. Shown when no app matches (set showWhen to "always" to always list it after app results).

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
- **Options** (override under `plugins.google` in `~/.config/neoscope/config.json`):
  - `providers`: allowlist of provider ids (`google`, `wikipedia`, `brave`); empty = all
  - `disabledProviders`: provider ids to remove from the allowlist/all set
  - `providerUrls`: per-provider `{query}` URL templates, e.g. `{"wikipedia": "https://en.wikipedia.org/w/index.php?search={query}"}`
  - `url`: legacy Google URL template `https://www.google.com/search?q={query}` (still honoured for Google)

Disabling every provider falls back to Google alone.

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/google ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `google` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
