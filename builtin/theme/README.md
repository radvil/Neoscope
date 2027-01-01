# Themes

Switch Neoscope colorschemes: /theme or /themes lists options, /theme <name> filters. Enter applies. Includes Follow system colors. On rows from the `theme-lovi` pack, Alt+Enter additionally runs `lovi-theme apply <variant>` (name minus the `lovi-` prefix, e.g. `lovi-sophia` → `lovi-theme apply sophia`) and still applies the Neoscope colorscheme; like the other side effects it only actually spawns in real side-effect mode (`applySideEffects` option / `NEOSCOPE_THEME_APPLY_SIDEEFFECTS=real`), otherwise it is reported as a dry-run plan. A missing `lovi-theme` binary is reported, not fatal.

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
