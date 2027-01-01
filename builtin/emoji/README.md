# Emoji Picker

Search emoji by name: emoji fire, emoji thumbs up, or :rocket:. Enter copies the emoji, Alt+Enter copies its :shortcode:. Index is built from compiled Unicode data at startup — no network, no runtime data files.

## Spec

- **ID:** `emoji`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `emoji` (bundled as `builtin/emoji/emoji`)
- **Triggers/command prefixes:** `/emoji `, `/emo `, `/emoji:`, `/emo:`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/emoji ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `emoji` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
