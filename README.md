# Neoscope

Neoscope is a fast keyboard-driven launcher/command palette for Linux (KDE Plasma focused), written in Rust with a Qt/QML GUI.

It includes a daemon + CLI, a GUI overlay, and a JSONL plugin system with bundled extra plugins.

## Features

- App launcher (desktop entries)
- Qt/QML overlay GUI
- Daemon + CLI
- Plugin system (JSONL v4, stdio)
- Slash-command plugins (`/yt`, `/emoji`, `/cmd`, `/tmux`, `/clip`, ...)

## Install (recommended: prebuilt bundle)

Neoscope ships as a prebuilt bundle (daemon + GUI + QML assets + plugins).  
> Note: a literal single static binary is not practical here because Neoscope includes a GUI, QML assets, and plugin executables.

### Option A — install from a local prebuilt tarball (easiest now)

If you already have the tarball (e.g. `neoscope-v1.0.0-linux-x86_64.tar.gz`):

```bash
NEOSCOPE_TARBALL=/path/to/neoscope-v1.0.0-linux-x86_64.tar.gz bash ./install.sh
```

```fish
env NEOSCOPE_TARBALL=/path/to/neoscope-v1.0.0-linux-x86_64.tar.gz bash ./install.sh
```

### Option B — install from a prebuilt release URL

When a prebuilt release asset is published:

```bash
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.0.0/install.sh | bash
```

```fish
curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.0.0/install.sh | bash
```

You can also point to a specific tarball URL:

```bash
NEOSCOPE_TARBALL_URL="https://github.com/radvil/Neoscope/releases/download/v1.0.0/neoscope-v1.0.0-linux-x86_64.tar.gz" \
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
NEOSCOPE_MODE=source curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.0.0/install.sh | bash
```

Or manually:

```bash
cargo build --manifest-path rs/Cargo.toml --release -p neoscope -p neoscope-gui
```

## Usage

```bash
neoscope daemon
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

Plugin locations:

- bundled: installed share `extras/` (or repo `extras/`)
- user overrides: `~/.config/neoscope/plugins/`

### Manual plugin install

```bash
mkdir -p ~/.config/neoscope/plugins
cp -r /path/to/plugin-folder ~/.config/neoscope/plugins/
```

Each plugin folder should contain `plugin.json` (and the executable named by `exec` for executable plugins). See `extras/<plugin>/README.md`.

### Bundled extra plugins

| Plugin | Trigger | Notes |
|---|---|---|
| `audio` | `/sink`, `/audio` | Switch default audio sink (pactl/wpctl) |
| `calculator` | math / `= ...` | Inline calculator |
| `clipboard` | `/clip`, `/cp` | Clipboard history via `cliphist` (optional) |
| `color` | `#hex`, `rgb(...)`, `hsl(...)` | Color converter + copy |
| `commandline` | `/cmd` | Allowlisted commands (dangerous commands require confirmation) |
| `converter` | `100 km to miles`, `USD to IDR` | Units + currency (background rates) |
| `emoji` | `/emoji ...`, `/emo ...`, `:smile:` | Emoji picker/copy |
| `google` | no app match | Web search |
| `qmlslot-demo` | `/slotdemo` | Disabled demo |
| `theme` | `/theme` | Switch/follow colorschemes |
| `theme-arlecchino/patricia/sophia/swampy` | `/theme` | Data-only theme packs |
| `tmux` | `/tmux`, `/mx` | Tmux session switch/attach |
| `window` | `/w`, `/win`, `/window` | Window switcher (KWin/busctl) |
| `youtube` | `/yt ...` | YouTube search |

## Uninstall

Remove installed binaries and bundled data:

```bash
rm -f ~/.local/bin/neoscope ~/.local/bin/neoscope-gui
rm -rf ~/.local/lib/neoscope ~/.local/share/neoscope
```

Optional: also remove user config and user plugin overrides:

```bash
rm -rf ~/.config/neoscope
```

> `~/.local/share/neoscope/extras/` contains bundled plugin binaries/assets.  
> `~/.config/neoscope/plugins/` contains your manually installed/override plugins.

## Packaging roadmap

Planned for future releases:

- [ ] GitHub Release prebuilt tarball asset (official)
- [ ] `.rpm` package (Fedora/Nobara)
- [ ] `.deb` package (Debian/Ubuntu)
- [ ] `neoscope self-uninstall` (prompt to remove plugins/config/data)
- [ ] `neoscope upgrade` (self-upgrade from GitHub release)

## Development

```bash
cargo fmt --manifest-path rs/Cargo.toml --all -- --check
cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
cargo build --manifest-path rs/Cargo.toml --workspace
```

## Release

```bash
./scripts/release.sh 1.0.0
```
