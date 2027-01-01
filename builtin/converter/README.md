# Converter

Unit and currency converter. 100 km to miles, 72f, 5 kg, 50rb IDR to USD. Enter copies the result, Alt+Enter copies the full equation. Currency rates refresh in the background (cached in memory).

## Spec

- **ID:** `converter`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `converter` (bundled as `builtin/converter/converter`)
- **Trigger:** query-based (no slash command prefix)
- **Options:**
  - `defaultCurrency`: `USD`
  - `currency`: `true`
  - `ratesUrl`: `https://open.er-api.com/v6/latest/USD`
  - `refreshSeconds`: `3600`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/converter ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `converter` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
