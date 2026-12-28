# QML Slot Demo

Example plugin for QML UI slots (detail + searchbar + row). Type /slotdemo to see it. Safe, display-only. (Rust port: slot rendering not implemented in Rust GUI.)

## Spec

- **ID:** `qmlslot-demo`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `false`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `qmlslot-demo` (bundled as `extras/qmlslot-demo/qmlslot-demo`)
- **Triggers/command prefixes:** `/slotdemo `, `/slotdemo:`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/qmlslot-demo ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `qmlslot-demo` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
