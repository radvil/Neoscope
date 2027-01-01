# Zoxide Directories

Jump to zoxide's most-frecency directories as tmux sessions, matching the semantics of `zmux` / `__tmux_session` without needing fzf in the terminal.

Type `/z` or `/zoxide` (optionally followed by keywords) to list zoxide entries. Enter opens or switches to the directory's tmux session; Alt+Enter starts a new session running `nvim` when the session does not exist yet.

## Behavior

- Session name is derived from the directory basename exactly like zmux: strip one leading `.`, uppercase, replace `.` with `-` (e.g. `/home/me/proj` → `PROJ`, `/home/me/.config` → `CONFIG`).
- **Session exists:**
  - if a tmux client is attached, it is switched to the session (`switch-client`);
  - otherwise a terminal window is spawned running `tmux attach -t <NAME>`.
- **Session missing:**
  - if a tmux client is attached, a detached session is created at the directory path (`tmux new-session -d -c <path>`), then the client switches to it (killed again if the switch fails);
  - otherwise a terminal window is spawned running `tmux new-session -s <NAME> -c <path>`.
- **Alt+Enter (nvim):** when creating a new session, the initial command is `nvim`. Existing sessions are just attached/switched to, same as zmux's second argument.

## Requirements

- `zoxide` on `PATH` (the plugin searches `zoxide query --list --score`)
- `tmux` on `PATH`
- A terminal emulator for the no-client case: `kitty`, `$TERMINAL` (with `-e`), or `xdg-terminal-exec`

`zmux` and `fzf` are not needed at runtime; this plugin reproduces the same session handoff in-process.

## Spec

- **ID:** `zoxide`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `zoxide` (bundled as `extras/zoxide/zoxide`)
- **Triggers/command prefixes:** `/z`, `/zoxide`
- **Options:**
  - `limit`: `8`

## Manual install

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/zoxide ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `zoxide` executable (same name as `exec`). Then reload Neoscope (or restart the daemon).
