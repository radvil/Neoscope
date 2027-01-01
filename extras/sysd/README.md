# Systemd User Units

Type `/sysd` or `/systemd` (optionally followed by keywords) to search `systemctl --user` services.

- **Enter**: inactive unit → `start`; active unit → `stop` (both ask for confirmation first).
- **Alt+Enter**: `restart` (asks for confirmation first).
- Active services get an `active` badge; subtitle shows `ACTIVE/SUB` plus the unit description.
- Requires `systemctl` with a working `--user` manager; lists only `.service` units.

## Spec

- **ID:** `sysd`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Executable:** `sysd` (bundled as `extras/sysd/sysd`)
- **Triggers/command prefixes:** `/sysd`, `/systemd`
- **Options:**
  - `limit`: `10`
