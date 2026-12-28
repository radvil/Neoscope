# Window Switcher

Find and focus open windows: /w, /win, /window (KWin WindowsRunner over D-Bus via busctl; KDE Plasma only; dormant elsewhere). Enter focuses the window.

## Spec

- **ID:** `window`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `window` (bundled as `extras/window/window`)
- **Triggers/command prefixes:** `/w `, `/win `, `/window `, `/w:`, `/win:`, `/window:`
- **Options:**
  - `limit`: `8`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/window ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `window` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
