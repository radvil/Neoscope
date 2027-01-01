# Command Line

Run registered commands only: /cmd [filter]. Defaults: Reboot and Power Off (KDE confirmation dialog), Lock Screen (two-step Enter confirmation), Clear Cache (all plugin caches + app index rebuild), Toggle Dark Mode, Toggle Transparency, Toggle Night Light (KWin `NightLight` inhibit/uninhibit; the long-lived plugin holds the inhibit cookie between activations, so toggling reflects this plugin's own inhibit). No arbitrary shell.

## Spec

- **ID:** `commandline`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `commandline` (bundled as `extras/commandline/commandline`)
- **Triggers/command prefixes:** `/cmd `, `/cmd:`
- **Keybindings:** `confirm` = `Return`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/commandline ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `commandline` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
