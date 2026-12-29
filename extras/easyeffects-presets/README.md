# EasyEffects Presets

List and load EasyEffects **output** presets from Neoscope.

- Prefixes: `/fx`, `/ee`, `/preset`, `/easyeffects` (e.g. `/fx music warm`)
- Enter: loads the selected output preset
- After a successful switch: shows a desktop notification via `notify-send` when `notify` is enabled

Works with both **native** and **Flatpak** EasyEffects installs (auto-detected).

## Spec

- **ID:** `easyeffects-presets`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `command`
- **Executable:** `easyeffects-presets` (bundled as `extras/easyeffects-presets/easyeffects-presets`)
- **Triggers/command prefixes:** `/fx`, `/ee`, `/preset`, `/easyeffects`
- **Options:**
  - `limit`: `15` (max results)
  - `mru`: `false` (plugin-local most-recently-used ordering)
  - `notify`: `true` (show desktop notification via `notify-send` after preset switch)
  - `mode`: `"auto"` (`"auto" | "native" | "flatpak"`)
  - `command`: `""` (native EasyEffects binary override, e.g. `easyeffects` or absolute path)
  - `flatpakAppId`: `"com.github.wwmm.easyeffects"`
  - `presetType`: `"output"` (output presets only)
  - `configPath`: `""` (optional override path to `easyeffectsrc`)
  - `presetDirs`: `[]` (optional extra output preset directories to scan)

User overrides go in `~/.config/neoscope/config.json` under `plugins.easyeffects-presets` (user config overrides manifest defaults), e.g.:

```json
{
  "plugins": {
    "easyeffects-presets": {
      "enabled": true,
      "notify": false
    }
  }
}
```

## Detection / fallback (native + Flatpak)

- **Command resolution (`auto`):** `command` override -> `easyeffects` in `PATH` -> Flatpak app (`flatpakAppId`).
- **Active preset:** CLI `-a output` first; fallback reads `lastLoadedOutputPreset` from config candidates:
  - `$XDG_CONFIG_HOME/easyeffects/db/easyeffectsrc` / `~/.config/easyeffects/db/easyeffectsrc`
  - `~/.var/app/<flatpakAppId>/config/easyeffects/db/easyeffectsrc`
- **Preset list:** scans `*.json` basenames from output dirs, deduped:
  - `$XDG_CONFIG_HOME/easyeffects/output` / `~/.config/easyeffects/output`
  - `$XDG_DATA_HOME/easyeffects/output` / `~/.local/share/easyeffects/output`
  - `~/.var/app/<flatpakAppId>/config/easyeffects/output`
  - `~/.var/app/<flatpakAppId>/data/easyeffects/output`
  - plus any `presetDirs` overrides
- **Load preset:** `easyeffects -l <preset>` (native) or `flatpak run --command=easyeffects <flatpakAppId> -l <preset>` (Flatpak).

## MRU ordering (limitation)

When `mru` is enabled, presets selected via this plugin are ordered by recent use.

- **Plugin-local only:** MRU is kept in plugin process memory. It resets when the plugin/daemon restarts.
- **Not global:** preset changes made outside Neoscope are not tracked as MRU (active preset is still detected).

## Notes

- Output presets only for now (`presetType` is reserved for future extension).
- Notification uses `notify-send`. If unavailable, preset loading still works.
