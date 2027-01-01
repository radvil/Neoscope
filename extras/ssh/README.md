# SSH Hosts

Type `/ssh` (optionally followed by keywords) to list hosts from `~/.ssh/config`.

- **Enter** runs `ssh-add` with the host's `IdentityFile` entries (bare `ssh-add` when a host declares none) instead of connecting. The passphrase prompt uses the KDE askpass (`ksshaskpass`, else `$SSH_ASKPASS`, else `ssh-askpass`) with no terminal; when no askpass program is available, a new instance of the default terminal runs ssh-add and closes itself on success (stays open in a shell on failure).
- **Alt+Enter** copies `ssh <alias>` to the clipboard.
- Subtitle shows `[user@]hostname[:port]` resolved from `HostName`/`User`/`Port` (falling back to the alias).
- Wildcard/pattern `Host` entries (`*`, `?`, `!`) are skipped; `Include` directives are not expanded (limitation).
- Terminal spawn order (fallback prompt handling only): `kitty`, `$TERMINAL` (`-e`), `xdg-terminal-exec`.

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
