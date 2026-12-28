# YouTube Search

Search YouTube by prefix: /yt <query> or /youtube <query>. Enter opens the results page in the default browser, Alt+Enter in a private window.

## Spec

- **ID:** `youtube`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `youtube` (bundled as `extras/youtube/youtube`)
- **Triggers/command prefixes:** `/yt `, `/youtube `, `/yt:`, `/youtube:`
- **Options:**
  - `url`: `https://www.youtube.com/results?search_query={query}`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/youtube ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `youtube` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
