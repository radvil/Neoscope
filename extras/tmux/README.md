# Tmux Sessions

Jump to tmux sessions: /tmux or /tmux <words> filters (bare tmux/mx aliases supported). Enter switches your attached tmux client (or attaches in a terminal if none), Alt+Enter always opens a new terminal window, Ctrl+D kills the selected session (attached sessions refused).

## Auto-focus attached session window (best-effort)

When a target session is already attached to a tmux client, activation also tries to focus the matching terminal desktop window (KDE/KWin via WindowsRunner). Controlled by `options.autoFocusOnSelect` (default `true`).

**Why this approach**
- tmux tells us whether a session has an attached client and its client PID (`#{client_pid}`), which we walk in `/proc` to identify the terminal emulator (falling back to common terminal names).
- Window focus ranks KWin `WindowsRunner` matches by:
  1. Titles containing `[tmux]` + the session name (highest priority if you configure `set-titles-string '[tmux] #S'`).
  2. Terminal windows (matching the attached client's terminal or known terminals) whose title contains the session name.
- Unrelated non-terminal windows (e.g., browsers with the session name in a tab title) are ignored so focus never jumps to a browser.
- It is best-effort: if no matching terminal window is found, the tmux switch/attach still succeeds.

**Why these tmux settings are recommended**
- `set-titles on` lets tmux update the terminal/window title.
- `set-titles-string '#S'` makes the title include the session name (`#S`), which gives the plugin a stable string to match.
- Without a session name in the title, the plugin cannot reliably identify which terminal window belongs to the attached session.

Example (tmux):

```tmux
set -g set-titles on
set -g set-titles-string '#S'
```

You can use a richer format as long as the session name (`#S`) is present, e.g. `#S | #W`.

Reload config after editing (live, no restart needed):

```bash
tmux source-file ~/.tmux.conf
# or, if you use XDG config:
tmux source-file ~/.config/tmux/tmux.conf
```

## Spec

- **ID:** `tmux`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Show when:** `always`
- **Executable:** `tmux` (bundled as `extras/tmux/tmux`)
- **Triggers/command prefixes:** `/tmux`, `/mx`, `/tmux `, `/mx `, `/tmux:`, `/mx:`
- **Keybindings:** `delete` = `Ctrl+D`
- **Options:**
  - `limit`: `8`
  - `mru`: `true` (plugin-local most-recently-used ordering)
  - `autoFocusOnSelect`: `true` (best-effort focus of attached terminal window on select)

## MRU ordering (limitation)

When `mru` is enabled, sessions you switch to via this plugin are ordered so the most recently blurred session appears near the top.

- **Plugin-local only:** MRU is kept in plugin process memory. It resets when the plugin/daemon restarts (e.g. after `install-local.sh` / daemon restart), so the first selection after restart has no previous session to promote yet; ordering improves on subsequent activations.
- **Not global:** tmux session switches made outside `/tmux` are not tracked.

## Manual install

Copy this plugin folder into your Neoscope plugins directory:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r extras/tmux ~/.config/neoscope/plugins/
```

The plugin folder must contain `plugin.json` and the `tmux` executable (same name as `exec`).

Then reload Neoscope (or restart the daemon). 
