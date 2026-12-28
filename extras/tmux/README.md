# Tmux Sessions

Jump to tmux sessions: /tmux or /tmux <words> filters (bare tmux/mx aliases supported). Enter switches your attached tmux client (or attaches in a terminal if none), Alt+Enter always opens a new terminal window, Ctrl+D kills the selected session (attached sessions refused).

## Spec

- **ID:** `tmux`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `tmux` (bundled as `extras/tmux/tmux`)
- **Triggers/command prefixes:** `/tmux`, `/mx`, `/tmux `, `/mx `, `/tmux:`, `/mx:`
- **Keybindings:** `delete` = `Ctrl+D`
- **Options:**
  - `limit`: `8`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/tmux ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `tmux` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
