# Neoscope

Neoscope is a fast keyboard-driven launcher/command palette for Linux (KDE Plasma focused), rewritten in Rust with a Qt/QML GUI.

It supports app search/launch, daemon IPC, and a plugin system (JSONL v4 over stdio) with bundled extra plugins.

## Features

- App launcher (desktop entries)
- Qt/QML overlay GUI
- Daemon + CLI (`neoscope daemon`, `neoscope search-apps`, etc.)
- Plugin system with extra plugins (calculator, web search, emoji, converter, audio, tmux, clipboard, themes, etc.)
- Slash-command mode (`/yt`, `/emoji`, `/cmd`, `/tmux`, `/clip`, ...)

## Requirements

- Linux (tested on KDE Plasma / Wayland)
- Rust toolchain (`cargo`)
- Qt 6 dev packages (Qt6 Base + Declarative/QML)

Fedora/Nobara:
```bash
sudo dnf install qt6-qtbase-devel qt6-qtdeclarative-devel gcc-c++
```

Arch:
```bash
sudo pacman -S qt6-base qt6-declarative base-devel
```

## Install (after GitHub release is published)

> Replace `radvil/Neoscope` with the GitHub repository.

```bash
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.0.0/install.sh | bash
```

```fish
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.0.0/install.sh | bash
```

The installer builds from source and installs user-local files under `~/.local` (no sudo):

- binaries/wrappers: `~/.local/bin/neoscope`, `~/.local/bin/neoscope-gui`
- app data: `~/.local/share/neoscope/` (UI, colorschemes, config, extras)

## Manual install (from source)

```bash
cargo build --manifest-path rs/Cargo.toml --release -p neoscope -p neoscope-gui
./scripts/dev-plugins.sh
```

Then run:

```bash
NEO_SCOPE_EXTRAS_DIR="$PWD/extras" ./rs/target/debug/neoscope daemon
NEO_SCOPE_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}" ./rs/target/debug/neoscope-gui
```

For a release-style local install without curl:

```bash
NEOSCOPE_REPO=radvil/Neoscope NEOSCOPE_VERSION=1.0.0 bash ./install.sh
```

(Or install manually by copying built binaries + `src/ui`, `src/colorschemes`, `src/config.json`, and `extras/`.)

## Usage

Start daemon:

```bash
neoscope daemon
```

Start GUI:

```bash
neoscope-gui
```

Useful CLI commands:

```bash
neoscope ping
neoscope open
neoscope toggle
neoscope hide
neoscope search-apps firefox
neoscope set-colorscheme tokyonight
neoscope cycle-colorscheme
```

## Plugins

Neoscope loads plugins from:

- bundled extras: `extras/` (or installed share dir)
- user plugins: `~/.config/neoscope/plugins/` (overrides by id)

### Manual plugin install (from GitHub / local folder)

1. Download/copy a plugin folder (must contain `plugin.json`, and the executable named by `exec` for executable plugins).
2. Copy it into your user plugins dir:

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r /path/to/plugin-folder ~/.config/neoscope/plugins/
```

3. Reload/restart Neoscope.

Each bundled plugin has its own spec in `extras/<plugin>/README.md`.

### Bundled extra plugins

| Plugin | Trigger | Notes |
|---|---|---|
| `audio` | `/sink`, `/audio` | Switch default audio sink (pactl/wpctl) |
| `calculator` | math query / `= ...` / `calc ...` | Inline calculator |
| `clipboard` | `/clip`, `/cp` | Clipboard history via `cliphist` (optional) |
| `color` | `#hex`, `rgb(...)`, `hsl(...)`, names | Color converter + copy |
| `commandline` | `/cmd` | Allowlisted commands with dangerous-command confirmation |
| `converter` | `100 km to miles`, `USD to IDR` etc. | Units + currency (rates fetched in background) |
| `emoji` | `/emoji ...`, `/emo ...`, `:smile:` | Emoji picker/copy |
| `google` | fallback / no app match | Web search (Google) |
| `qmlslot-demo` | `/slotdemo` | Disabled demo plugin (QML slot demo assets) |
| `theme` | `/theme` | Switch/follow colorschemes |
| `theme-arlecchino` | `/theme` (data pack) | Lovi Arlecchino theme pack |
| `theme-patricia` | `/theme` (data pack) | Lovi Patricia theme pack |
| `theme-sophia` | `/theme` (data pack) | Lovi Sophia theme pack |
| `theme-swampy` | `/theme` (data pack) | Lovi Swampy theme pack |
| `tmux` | `/tmux`, `/mx` | Tmux session switch/attach |
| `window` | `/w`, `/win`, `/window` | Window switcher (KWin/busctl) |
| `youtube` | `/yt ...`, `/youtube ...` | YouTube search |

## Plugin spec (v4 JSONL)

Plugins are executable processes speaking JSONL over stdin/stdout.

- Request: `{"id":1,"method":"init|search|activate|action|shutdown","params":{...}}`
- Response: `{"id":1,"result":{...}}` or `{"id":1,"error":{...}}`

See `extras/*/README.md` for per-plugin behavior/options.

## Development

```bash
cargo fmt --manifest-path rs/Cargo.toml --all -- --check
cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
cargo build --manifest-path rs/Cargo.toml --workspace
```

## Release

Use the helper script:

```bash
./scripts/release.sh 1.0.0
```

After remote is configured, push/tag as needed.

## Safety notes

Some plugins can trigger real system actions (audio switch, tmux attach, commands). Dangerous commands (reboot/poweroff) require confirmation and should be used carefully.
