# Clipboard History

Search your clipboard history via cliphist (optional dependency: cliphist must be installed and its watcher service running — without it this plugin is dormant). Type /clip or /cp for recent entries, or /clip <words> to filter. Enter copies the full entry back to the clipboard, Alt+Enter copies the preview line, Ctrl+D deletes the entry. Text entries only.

## Spec

- **ID:** `clipboard`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `clipboard` (bundled as `extras/clipboard/clipboard`)
- **Triggers/command prefixes:** `/clip`, `/cp`
- **Keybindings:** `delete` = `Ctrl+D`
- **Options:**
  - `limit`: `12`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/clipboard ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `clipboard` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
