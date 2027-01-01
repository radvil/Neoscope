# Themes

Switch Neoscope colorschemes: /theme or /themes lists options, /theme <name> filters. Enter applies. Includes Follow system colors.

## Spec

- **ID:** `theme`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `theme` (bundled as `builtin/theme/theme`)
- **Triggers/command prefixes:** `/theme `, `/themes `, `/theme:`, `/themes:`
- **Options:**
  - `limit`: `12`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/theme ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `theme` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
