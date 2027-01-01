# SSH Hosts

Type `/ssh` (optionally followed by keywords) to list hosts from `~/.ssh/config`.

- **Enter** opens a terminal running `ssh <alias>`.
- **Alt+Enter** copies `ssh <alias>` to the clipboard.
- Subtitle shows `[user@]hostname[:port]` resolved from `HostName`/`User`/`Port` (falling back to the alias).
- Wildcard/pattern `Host` entries (`*`, `?`, `!`) are skipped; `Include` directives are not expanded (limitation).
- Terminal spawn order: `kitty`, `$TERMINAL` (`-e`), `xdg-terminal-exec`.

## Spec

- **ID:** `ssh`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Executable:** `ssh` (bundled as `extras/ssh/ssh`)
- **Triggers/command prefixes:** `/ssh`
- **Options:**
  - `limit`: `8`
  - `config`: `""` (override path; default `~/.ssh/config`)
