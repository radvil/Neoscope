# Color Converter

Convert colors between HEX, RGB, HSL and HSV, with alpha/opacity. Type #ff0033, #ff003380, rgba(255,0,51,0.5), hsl(348,100%,50%) or a color name (red, transparent). Enter copies the selected format, Alt+Enter copies all formats. The search-bar icon shows the actual color as a swatch.

## Spec

- **ID:** `color`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `color` (bundled as `builtin/color/color`)
- **Trigger:** query-based (no slash command prefix)

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/color ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `color` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
