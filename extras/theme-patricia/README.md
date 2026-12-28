# Lovi Patricia Theme

Data-only Lovi Patricia theme pack (colors + optional wallpaper/nvim side-effect metadata). Side effects are dry-run by default.

## Spec

- **ID:** `theme-patricia`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** data-only theme pack
- **Show when:** `always`
- **Trigger:** query-based (no slash command prefix)
- **Options:**
  - `nvimReloadCommand`: `LoviReload patricia`
- **Themes provided:** `lovi-patricia`
  - `lovi-patricia` wallpaper: `/home/radvil/Pictures/Wallpapers/1440p/wpp-light-mode.png` (dry-run by default)
  - `lovi-patricia` nvim reload: `LoviReload {variant}` (dry-run by default)

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/theme-patricia ~/.config/neoscope/plugins/
```

Then reload Neoscope (or restart the daemon). 
