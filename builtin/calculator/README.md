# Calculator

Inline calculator. Shows when the query is an arithmetic expression or prefixed with = or calc.

## Spec

- **ID:** `calculator`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `calculator` (bundled as `builtin/calculator/calculator`)
- **Trigger:** query-based (no slash command prefix)

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r builtin/calculator ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `calculator` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
