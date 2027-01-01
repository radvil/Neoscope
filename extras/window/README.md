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
  - `mru`: `true` (plugin-local most-recently-used ordering)

## MRU ordering (limitation)

When `mru` is enabled, windows you switch to via this plugin are ordered so the most recently blurred window appears near the top (Alt-Tab-like, for `/w`-driven switching).

- **Plugin-local only:** MRU is kept in plugin process memory. It resets when the plugin/daemon restarts (e.g. after `install-local.sh` / daemon restart), so the first selection after restart has no previous window to promote yet; ordering improves on subsequent activations.
- **Not global:** focus changes made outside `/w` (normal Alt-Tab, clicking windows, taskbar) are not tracked.

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/window ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `window` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
