# Lovi Swampy Theme

Data-only Lovi Swampy theme pack (colors + optional wallpaper/nvim side-effect metadata). Side effects are dry-run by default.

## Spec

- **ID:** `theme-swampy`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** data-only theme pack
- **Show when:** `always`
- **Trigger:** query-based (no slash command prefix)
- **Options:**
  - `nvimReloadCommand`: `LoviReload swampy`
- **Themes provided:** `lovi-swampy`
  - `lovi-swampy` wallpaper: `/home/radvil/Pictures/Wallpapers/1440p/swampy.jpg` (dry-run by default)
  - `lovi-swampy` nvim reload: `LoviReload {variant}` (dry-run by default)

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/theme-swampy ~/.config/neoscope/plugins/
```

Then reload Neoscope (or restart the daemon). 
