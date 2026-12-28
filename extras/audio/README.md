# Audio Sink

Switch the default audio output: /sink or /audio lists devices, /sink <words> filters (bare sink/audio still work). Enter switches the default and moves playing streams, Alt+Enter switches the default only, Ctrl+D toggles mute. Uses pactl (PipeWire/PulseAudio) with a wpctl fallback.

## Spec

- **ID:** `audio`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `audio` (bundled as `extras/audio/audio`)
- **Triggers/command prefixes:** `/sink `, `/audio `, `/sink:`, `/audio:`
- **Keybindings:** `mute` = `Ctrl+D`
- **Options:**
  - `limit`: `8`

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/audio ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `audio` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
