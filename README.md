# Neoscope

Neoscope is a fast keyboard-driven launcher/command palette for Linux (KDE Plasma focused), written in Rust with a Qt/QML GUI.

It includes a daemon + CLI, a GUI overlay, and a JSONL plugin system with builtin plugins plus optional extras.

## Features

- App launcher (desktop entries), including **experimental** `Alt+<desktop-number>` to open an app on a specific virtual desktop (KDE/KWin shortcut route; enabled by default, disable with `"openAppOnDesktop": false` in `config.json`)
- Qt/QML overlay GUI
- Daemon + CLI
- Plugin system (JSONL v4, stdio)
- Slash-command plugins (`/emoji`, `/theme`, ...; optional extras add `/cmd`, `/yt`, `/tmux`, `/clip`)

## Install (recommended: prebuilt bundle)

Neoscope ships as a prebuilt bundle (daemon + GUI + QML assets + plugins).  
> Note: a literal single static binary is not practical here because Neoscope includes a GUI, QML assets, and plugin executables.

### Option A — install from a local prebuilt tarball (easiest now)

If you already have the tarball (e.g. `neoscope-v1.2.2-linux-x86_64.tar.gz`):

```bash
NEOSCOPE_TARBALL=/path/to/neoscope-v1.2.7-linux-x86_64.tar.gz bash ./install.sh
```

```fish
env NEOSCOPE_TARBALL=/path/to/neoscope-v1.2.7-linux-x86_64.tar.gz bash ./install.sh
```

For clean-Nobara/Fedora tarball validation before release, see `scripts/tarball-verification.md` (includes `scripts/verify-tarball.sh`).

### Option B — install from a prebuilt release URL

When a prebuilt release asset is published:

```bash
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.2.7/install.sh | bash
```

```fish
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.2.7/install.sh | bash
```

You can also point to a specific tarball URL:

```bash
NEOSCOPE_TARBALL_URL="https://github.com/radvil/Neoscope/releases/download/v1.2.7/neoscope-v1.2.7-linux-x86_64.tar.gz" \
  bash ./install.sh
```

## Install (alternative: build from source)

Requires Rust toolchain + Qt6 dev packages.

Fedora/Nobara:
```bash
sudo dnf install qt6-qtbase-devel qt6-qtdeclarative-devel gcc-c++
```

Arch:
```bash
sudo pacman -S qt6-base qt6-declarative base-devel
```

Build/install from source via installer:

```bash
NEOSCOPE_MODE=source curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.2.7/install.sh | bash
```

Or manually:

```bash
cargo build --manifest-path rs/Cargo.toml --release --workspace
```

## Usage

Run manually:

```bash
neoscope daemon start
neoscope-gui
```

Or install/enable the user service (installed by `install.sh`):

```bash
systemctl --user daemon-reload
systemctl --user enable --now neoscope.service
```

> `neoscope.service` binds to `graphical-session.target` so `DISPLAY`/`WAYLAND_DISPLAY` are available after a reboot. If you are upgrading from an older version where the service was already enabled, run `systemctl --user daemon-reload && systemctl --user reenable neoscope.service`.

Check status/logs:

```bash
systemctl --user status neoscope.service
journalctl --user -u neoscope.service -f
```

Useful CLI commands:

```bash
neoscope daemon status
neoscope daemon reload
neoscope force-reload
neoscope logs
neoscope daemon clear-cache
neoscope daemon search <query>
neoscope daemon run <plugin> <id> [--yes]
neoscope gui open
neoscope gui toggle
neoscope gui hide
neoscope gui list-colorschemes
neoscope gui set-colorscheme tokyonight
neoscope gui set-colorscheme auto
neoscope gui cycle-colorscheme
neoscope gui suicide-on-idle on|off
neoscope plugin list
```

If the GUI gets wedged (toggle/shortcuts stop responding but the daemon is
healthy), run `neoscope force-reload` to reload daemon config and restart the
GUI process. Run `neoscope logs` to see GUI/daemon errors when something is
wrong.

### GUI idle memory

- **Exit-on-idle (opt-in):** Set `"suicideOnIdle": true` (and optional `"respawnTimeoutMs": 30000`, minimum `1000`) in `~/.config/neoscope/config.json`, or run `neoscope gui suicide-on-idle on`. When enabled (default `false`), `neoscope-gui` exits after being hidden for the timeout and reopens on demand via your `neoscope-gui toggle` / `neoscope-gui open` shortcut.

## Plugins

Plugin locations:

- Builtin: installed share `builtin/` (or repo `builtin/` in a source checkout) — always installed
- Extras: optional plugins, installed on demand into `~/.config/neoscope/plugins/<id>/` (legacy dev installs may also have them in share `extras/`)
- User overrides: `~/.config/neoscope/plugins/<id>/`

Discovery priority is user > builtin > extras. If a user plugin uses the same `id` as a builtin or extras plugin, the user plugin overrides it. A disabled user override also hides the plugin with that `id`.

### Manual plugin install

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r /path/to/plugin-folder ~/.config/neoscope/plugins/
```

Each plugin folder should contain `plugin.json` (and the executable named by `exec` for executable plugins). See `builtin/<plugin>/README.md` and `extras/<plugin>/README.md`.

Extras are not installed by default. From a source checkout, build the plugin binary first, then install the folder:

```bash
cargo build --manifest-path rs/Cargo.toml --release -p neoscope-plugin-youtube
cp rs/target/release/youtube extras/youtube/youtube
neoscope plugin install extras/youtube
```

`neoscope plugin install` also accepts a `.tar.gz`/`.zip` archive or URL.

### Plugin prefix standard

Plugin `commandPrefixes` must be unambiguous and owned by the plugin. The following single-character prefixes are reserved by core syntax and MUST NOT be declared by plugins:

- `/` — slash-command namespace/root
- `:` — colon/shortcode namespace/root

Rules for plugin authors:

- Use a named prefix such as `/emo`, `/emoji`, `emoji`, `/w`, or `:emo`; never declare a bare reserved delimiter like `"/"` or `":"`.
- Prefix matching is case-insensitive and longest-prefix-first. Avoid claiming prefixes owned by another plugin; duplicates emit a warning.
- A plugin's prefix list lives in `plugin.json` `commandPrefixes` and may be overridden by `config.plugins.<id>.commandPrefixes`.
- Optional `plugin.json` `commandPlaceholder` sets the search input placeholder while that plugin's prefix is active (e.g. `/yt` → `Search YouTube…`); core falls back to `Search…`.
- Plugin-specific syntax must be handled by the plugin using the resolved prefixes; core only routes by manifest/config data.

> `neoscope plugin install <url-or-path>` installs a plugin directory, archive (`.tar.gz`/`.zip`) or URL into `~/.config/neoscope/plugins/<id>/`.

### Builtin plugins (always installed)

| Plugin | Trigger | Notes |
|---|---|---|
| `calculator` | math / `= ...` | Inline calculator |
| `color` | `#hex`, `rgb(...)`, `hsl(...)` | Color converter + copy |
| `converter` | `100 km to miles`, `USD to IDR` | Units + currency (background rates) |
| `emoji` | `/emoji ...`, `/emo ...`, `:smile:` | Emoji picker/copy |
| `google` | no app match | Web search |
| `theme` | `/theme` | Switch/follow colorschemes |
| `ls` | `/ls` | List installed extras prefixes (Enter applies prefix, Alt+Enter copies) |

### Extras plugins (optional, install on demand)

| Plugin | Trigger | Notes |
|---|---|---|
| `audio` | `/sink`, `/audio` | Switch default audio sink (pactl/wpctl) |
| `clipboard` | `/clip`, `/cp` | Clipboard history via `cliphist` (optional) |
| `commandline` | `/cmd` | Allowlisted commands (Reboot/Power Off use KDE `LogoutPrompt`; Lock Screen requires two-step Enter; `config.json` `commands` patch defaults by `id`, and overriding `argv` without `dangerous` requires confirmation) |
| `easyeffects-presets` | `/fx` | EasyEffects presets |
| `qmlslot-demo` | `/slotdemo` | Disabled demo |
| `theme-*` (data-only packs) | `/theme` | Data-only theme packs (lovi + gruvbox/hackerman/nord/rosepine) |
| `tmux` | `/tmux`, `/mx` | Tmux session switch/attach |
| `window` | `/w`, `/win`, `/window` | Window switcher (KWin/busctl) |
| `ssh` | `/ssh` | SSH hosts from `~/.ssh/config` (Enter runs `ssh-add` for the host's IdentityFiles via KDE askpass, terminal fallback; Alt+Enter copies `ssh` command) |
| `ps` | `/ps` | Search processes; Enter SIGTERM, Alt+Enter SIGKILL (confirmed) |
| `sysd` | `/sysd`, `/systemd` | systemd --user services: start/stop/restart (all confirmed) |
| `youtube` | `/yt ...` | YouTube search |
| `zoxide` | `/z`, `/zoxide` | Jump to zoxide directories as tmux sessions (zmux-compatible; Alt+Enter = nvim) |

## Uninstall

If you enabled the systemd user service:

```bash
systemctl --user disable --now neoscope.service
rm -f ~/.config/systemd/user/neoscope.service
systemctl --user daemon-reload
```

Remove installed binaries and bundled data:

```bash
rm -f ~/.local/bin/neoscope ~/.local/bin/neoscope-gui
rm -rf ~/.local/lib/neoscope ~/.local/share/neoscope
```

Optional: also remove user config and user plugin overrides:

```bash
rm -rf ~/.config/neoscope
```

> `~/.local/share/neoscope/builtin/` contains builtin plugin binaries/assets.
> `~/.config/neoscope/plugins/` contains your manually installed extras/overrides.
> Old installs may still have `~/.local/share/neoscope/extras/` (legacy extras dir; safe to remove).

## Development

```bash
cargo fmt --manifest-path rs/Cargo.toml --all -- --check
cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
cargo build --manifest-path rs/Cargo.toml --workspace
```

Local install from the working tree (daemon + GUI + builtin plugins, optional extras):

```bash
./scripts/install-local.sh --extras=none        # builtin plugins only
./scripts/install-local.sh --extras=all         # builtin + every extras plugin
./scripts/install-local.sh --extras=tmux,window # pick specific extras
./scripts/install-local.sh --dry-run            # show actions without changing anything
```

`NEOSCOPE_PREFIX` overrides the install prefix (default `~/.local`).

