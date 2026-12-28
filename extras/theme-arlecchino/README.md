# Lovi Arlecchino Theme

Data-only Lovi Arlecchino theme pack (colors + optional wallpaper/nvim side-effect metadata). Side effects are dry-run by default.

## Spec

- **ID:** `theme-arlecchino`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** data-only theme pack
- **Show when:** `always`
- **Trigger:** query-based (no slash command prefix)
- **Options:**
  - `nvimReloadCommand`: `LoviReload arlecchino`
- **Themes provided:** `lovi-arlecchino`
  - `lovi-arlecchino` wallpaper: `/home/radvil/Pictures/Wallpapers/1440p/arlecchino.jpg` (dry-run by default)
  - `lovi-arlecchino` nvim reload: `LoviReload {variant}` (dry-run by default)

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/theme-arlecchino ~/.config/neoscope/plugins/
```

Then reload Neoscope (or restart the daemon). 
