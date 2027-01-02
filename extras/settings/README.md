# KDE Settings

Search KDE System Settings modules: `/settings [filter]` or `/system [filter]`. Enter opens the selected settings page, matching KRunner-style KCM discovery from installed `kcm*.desktop` entries.

## Spec

- **ID:** `settings`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `settings` (bundled as `extras/settings/settings`)
- **Triggers/command prefixes:** `/settings `, `/system `, `/settings:`, `/system:`
- **Options:**
  - `limit`: `12`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/settings ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `settings` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon).
