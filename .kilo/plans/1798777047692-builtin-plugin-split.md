# Extras plugin: `zoxide` (zmux-compatible tmux handoff)

## Goal

New opt-in extras plugin that lists `zoxide` frecency entries inside Neoscope and, on Enter, hands off to a tmux session using the **same semantics as the user's `zmux` / `__tmux_session`** dotfiles helpers:
- session name derived from the directory basename (`strip leading "."`, uppercase, `.` → `-`);
- existing session → `switch-client` on the user's attached tmux client, or terminal attach when nobody is attached;
- missing session → create detached at that path and switch, or spawn a terminal there when no client;
- Alt+Enter = the `nvim` variant (`tmux new -c PATH nvim`) when creating a new session.

No core changes; standalone extras plugin, no runtime dependency on `zmux`/`fzf`. `zmux` itself stays untouched.

## New files

- `rs/plugins/zoxide/Cargo.toml` (package `neoscope-plugin-zoxide`) + `src/main.rs`
- `extras/zoxide/plugin.json`, `extras/zoxide/zoxide.svg`, `extras/zoxide/README.md`
- Register crate in `rs/Cargo.toml` workspace members.

## Manifest (`extras/zoxide/plugin.json`)

```json
{
  "id": "zoxide",
  "name": "Zoxide Directories",
  "version": "1.0.0",
  "api": 4,
  "enabled": true,
  "description": "Jump to zoxide directories as tmux sessions (zmux-compatible). /z or /zoxide filters; Enter opens/switches the tmux session, Alt+Enter starts nvim in a new session.",
  "icon": "zoxide.svg",
  "searchBarIcon": "zoxide.svg",
  "showWhen": "always",
  "exec": "zoxide",
  "commandPrefixes": ["/z", "/zoxide"],
  "options": {
    "limit": 8
  }
}
```

## Search (`search`)

- Extract the remainder exactly like the `tmux` plugin (`extract(query, prefixes, command_remainder)`).
- Run `zoxide query --list --score -- <keywords...>` (no keywords → plain `--list --score`). Capture stdout; pass keywords as separate argv words (no shell).
- Parse each line: first whitespace token = score (f64), remainder of the line = path. Skip unparseable lines. Keep zoxide's frecency order (stable sort by score desc if needed); truncate to `options.limit` (default 8).
- Skip entries whose directory no longer exists or whose derived session name is empty.
- One `tmux list-sessions -F '#{session_name}\t#{session_attached}'` call per search to build a map (single subprocess, not per row).
- Rows (follow `tmux` plugin conventions):
  ```json
  {
    "kind": "zoxide",
    "plugin": "zoxide",
    "provider": "zoxide",
    "title": "<dir basename>",
    "subtitle": "<full path> · Enter: tmux session · Alt+Enter: nvim",
    "icon": "zoxide.svg",
    "searchBarIcon": "zoxide.svg",
    "uiSlot": "",
    "badge": "attached" | "",
    "payload": { "path": "<abs path>", "session": "<derived name>" }
  }
  ```
  Badge `attached` only when the derived session exists and has a client attached (same convention as the tmux plugin).
- If `zoxide` (or `tmux`) is missing, return an empty list (same behavior as tmux plugin without tmux).

## Session naming (must match `__get_session_name` exactly)

```rust
fn session_name_for(path: &str) -> String {
    let base = Path::new(path).file_name()?.to_string_lossy();
    let base = base.strip_prefix('.').unwrap_or(&base);
    base.to_ascii_uppercase().replace('.', "-")
}
```

Examples: `/home/me/project` → `PROJECT`; `/home/me/.config` → `CONFIG`; `/home/me/my.project` → `MY-PROJECT`. Empty result → skip row. Note: same-basename dirs collide into one session (same as zmux).

## Activate (Enter / Alt+Enter)

`secondary = true` for Alt+Enter = nvim variant (only affects **new** sessions, matching zmux).

1. Read `path`, `session` from payload; require `Path::is_dir(path)` and non-empty session name; require `tmux` on PATH.
2. `session_exists = tmux has-session -t NAME`.
3. Session exists:
   - try `switch_most_recent_client(NAME)` (port from `rs/plugins/tmux/src/main.rs:323-352`: pick newest `#{client_name}` TTY from `list-clients` and `tmux switch-client -c <tty> -t NAME`);
   - on failure/no client: spawn terminal running `tmux attach -t NAME`.
4. Session missing:
   - if an attached client exists: `tmux new-session -s NAME -d -c PATH [nvim]`, then `switch-client -c <tty> -t NAME`; on switch failure kill the just-created session (`tmux kill-session -t NAME`) and fall back to step 4b;
   - else: spawn terminal running `tmux new-session -s NAME -c PATH [nvim]` (foreground attach).
5. Return `{"ok": true}` on success (GUI hides overlay); `{"ok": false, "error": "..."}` on failure.

Terminal spawn helper (port from `tmux` plugin `terminal_attach_argv`, generalized to arbitrary tmux argv, args after `-e`): `kitty …`, else `$TERMINAL -e …` (shell-split via copied `shell_split_like`), else `xdg-terminal-exec …`; spawn with null stdio. Copy small helpers into the plugin (`run_tmux`, `which`, `shell_split_like`, `switch_most_recent_client`); plugin crates cannot share code with `rs/plugins/tmux` and this is out of scope for the plugin SDK.

No KWin window focus in v1 (optional later; could port `focus_window_for_session`).

## Tests

Unit tests in `rs/plugins/zoxide/src/main.rs` (no real zoxide/tmux needed):
- `session_name_for` table incl. leading dot, dotted names, trailing slash, empty/root.
- zoxide `--list --score` parser: scores, paths with spaces, malformed lines skipped, limit/order.
- tmux session map parser (`name\tattached`) and row JSON badge/payload.
- Terminal argv construction for `kitty`/`$TERMINAL`/`xdg-terminal-exec` (pure function).
- Activate decision table with abstracted runner (like tmux plugin tests) for: exists+attached → switch-client; exists+no client → terminal attach; missing+attached → new -d + switch; missing+no client → terminal new; failure → kill created session.

## Docs / integration

- `extras/zoxide/README.md`: triggers, zmux naming rule, behavior table, dependencies (`zoxide`, `tmux`), options, manual install steps (`neoscope plugin install ./extras/zoxide`).
- `README.md`: add `zoxide` row to the **Extras plugins** table.
- No change to `extras/tmux` (both can coexist; tmux lists sessions, zoxide creates/switches by directory).

## Validation

- `cargo fmt --check`, `cargo clippy --workspace -D warnings`, `cargo test --workspace`.
- `./scripts/install-local.sh --extras=zoxide` (or build + `neoscope plugin install`), reload daemon.
- Manual: `/z` lists entries by frecency and filters; Enter with tmux client attached switches client; Enter with no client opens a terminal attached to the session (creating it at the path); Alt+Enter on a new path creates the session running `nvim`; existing session + Alt+Enter just attaches/switches; attached badge shown; paths with spaces work; zoxide entries with deleted dirs are skipped.
- `neoscope checkhealth` reports no errors for the new plugin.
