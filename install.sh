#!/usr/bin/env bash
# Neoscope installer (user-local, no sudo).
#
# Prebuilt (recommended when release asset exists):
#   curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.2.4/install.sh | bash
#
# Build from source:
#   NEOSCOPE_MODE=source curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v1.2.4/install.sh | bash
#
# Env:
#   NEOSCOPE_VERSION      Version (default: release version below)
#   NEOSCOPE_REPO         GitHub OWNER/REPO (default: radvil/Neoscope)
#   NEOSCOPE_PREFIX       Install prefix (default: ~/.local)
#   NEOSCOPE_MODE         auto|prebuilt|source (default: auto)
#   NEOSCOPE_TARBALL_URL  Prebuilt tarball URL (overrides default)
#   NEOSCOPE_TARBALL      Local prebuilt tarball path

set -euo pipefail

VERSION="${NEOSCOPE_VERSION:-1.2.4}"
REPO="${NEOSCOPE_REPO:-radvil/Neoscope}"
PREFIX="${NEOSCOPE_PREFIX:-$HOME/.local}"
MODE="${NEOSCOPE_MODE:-auto}"
BIN_DIR="$PREFIX/bin"
LIB_DIR="$PREFIX/lib/neoscope"
SHARE_DIR="$PREFIX/share/neoscope"
DEFAULT_TARBALL_URL="https://github.com/${REPO}/releases/download/v${VERSION}/neoscope-${VERSION}-linux-x86_64.tar.gz"
TARBALL_URL="${NEOSCOPE_TARBALL_URL:-$DEFAULT_TARBALL_URL}"
TARBALL="${NEOSCOPE_TARBALL:-}"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing required command: $1" >&2; exit 1; }; }

install_system_deps() {
  local kind="$1" # runtime|build
  local id like
  id=""
  like=""
  if [ -f /etc/os-release ]; then
    # shellcheck disable=SC1091
    . /etc/os-release
    id="${ID:-}"
    like="${ID_LIKE:-}"
  fi
  echo ""
  echo "==> Installing system dependencies ($kind)"
  if echo "$id $like" | grep -Eq 'fedora|nobara|rhel'; then
    if [ "$kind" = "build" ]; then
      sudo dnf install -y qt6-qtbase-devel qt6-qtdeclarative-devel gcc-c++
    else
      sudo dnf install -y qt6-qtbase qt6-qtdeclarative
    fi
  elif echo "$id $like" | grep -Eq 'arch'; then
    if [ "$kind" = "build" ]; then
      sudo pacman -S --needed --noconfirm qt6-base qt6-declarative base-devel
    else
      sudo pacman -S --needed --noconfirm qt6-base qt6-declarative
    fi
  else
    echo "Unsupported distro for auto-install. Please install Qt6 dependencies manually:" >&2
    echo "  Fedora/Nobara: sudo dnf install qt6-qtbase-devel qt6-qtdeclarative-devel gcc-c++" >&2
    echo "  Arch:          sudo pacman -S qt6-base qt6-declarative base-devel" >&2
    return 1
  fi
}

echo "==> Neoscope v${VERSION} installer"
echo "    mode:   $MODE"
echo "    prefix: $PREFIX"

need tar
TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

install_from_dir() {
  local SRC="$1"
  local SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
  echo "==> Installing files"
  mkdir -p "$BIN_DIR" "$LIB_DIR" "$SHARE_DIR/ui" "$SHARE_DIR/colorschemes" "$SHARE_DIR/extras" "$SHARE_DIR/systemd/user" "$SYSTEMD_USER_DIR"
  install -m 0755 "$SRC/lib/neoscope/neoscope" "$LIB_DIR/neoscope"
  install -m 0755 "$SRC/lib/neoscope/neoscope-gui" "$LIB_DIR/neoscope-gui"
  cp -R "$SRC/share/neoscope/ui/." "$SHARE_DIR/ui/"
  cp -R "$SRC/share/neoscope/colorschemes/." "$SHARE_DIR/colorschemes/"
  cp "$SRC/share/neoscope/config.json" "$SHARE_DIR/config.json"
  cp -R "$SRC/share/neoscope/extras/." "$SHARE_DIR/extras/"
  if [ -d "$SRC/share/neoscope/systemd/user" ]; then
    cp -R "$SRC/share/neoscope/systemd/user/." "$SHARE_DIR/systemd/user/"
  fi

  cat > "$BIN_DIR/neoscope" <<'WRAP'
#!/usr/bin/env bash
set -euo pipefail
PREFIX="${NEOSCOPE_PREFIX:-$HOME/.local}"
export NEO_SCOPE_UI_DIR="${NEO_SCOPE_UI_DIR:-$PREFIX/share/neoscope/ui}"
export NEO_SCOPE_DIR="${NEO_SCOPE_DIR:-$PREFIX/share/neoscope}"
export NEO_SCOPE_EXTRAS_DIR="${NEO_SCOPE_EXTRAS_DIR:-$PREFIX/share/neoscope/extras}"
exec "$PREFIX/lib/neoscope/neoscope" "$@"
WRAP
  chmod +x "$BIN_DIR/neoscope"

  cat > "$BIN_DIR/neoscope-gui" <<'WRAP'
#!/usr/bin/env bash
set -euo pipefail
PREFIX="${NEOSCOPE_PREFIX:-$HOME/.local}"
export NEO_SCOPE_UI_DIR="${NEO_SCOPE_UI_DIR:-$PREFIX/share/neoscope/ui}"
export NEO_SCOPE_DIR="${NEO_SCOPE_DIR:-$PREFIX/share/neoscope}"
export NEO_SCOPE_EXTRAS_DIR="${NEO_SCOPE_EXTRAS_DIR:-$PREFIX/share/neoscope/extras}"
exec "$PREFIX/lib/neoscope/neoscope-gui" "$@"
WRAP
  chmod +x "$BIN_DIR/neoscope-gui"

  cat > "$SYSTEMD_USER_DIR/neoscope.service" <<UNIT
[Unit]
Description=Neoscope daemon
Documentation=https://github.com/radvil/Neoscope

[Service]
Type=simple
ExecStart=$BIN_DIR/neoscope daemon
Restart=on-failure
RestartSec=1

[Install]
WantedBy=default.target
UNIT
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi

  echo "==> Installed"
  echo "  $BIN_DIR/neoscope"
  echo "  $BIN_DIR/neoscope-gui"
  echo "  $SHARE_DIR/"
  echo "  $SYSTEMD_USER_DIR/neoscope.service"
}

try_prebuilt() {
  if [ -n "$TARBALL" ]; then
    echo "==> Using local tarball: $TARBALL"
    mkdir -p "$TMP/prebuilt"
    tar -xzf "$TARBALL" -C "$TMP/prebuilt" --strip-components=1
    install_from_dir "$TMP/prebuilt"
    return 0
  fi
  need curl
  echo "==> Downloading prebuilt tarball: $TARBALL_URL"
  if curl -fsSL "$TARBALL_URL" -o "$TMP/neoscope.tar.gz"; then
    mkdir -p "$TMP/prebuilt"
    tar -xzf "$TMP/neoscope.tar.gz" -C "$TMP/prebuilt" --strip-components=1
    install_from_dir "$TMP/prebuilt"
    return 0
  fi
  return 1
}

build_from_source() {
  need curl
  need cargo
  local ARCHIVE_URL="https://github.com/${REPO}/archive/refs/tags/v${VERSION}.tar.gz"
  echo "==> Downloading source archive: $ARCHIVE_URL"
  curl -fsSL "$ARCHIVE_URL" -o "$TMP/src.tar.gz"
  mkdir -p "$TMP/src"
  tar -xzf "$TMP/src.tar.gz" -C "$TMP/src" --strip-components=1
  cd "$TMP/src"
  install_system_deps build
  echo "==> Building release binaries (requires Qt6 dev packages + Rust toolchain)"
  cargo build --manifest-path rs/Cargo.toml --release -p neoscope -p neoscope-gui \
    -p neoscope-plugin-calculator -p neoscope-plugin-google -p neoscope-plugin-youtube \
    -p neoscope-plugin-emoji -p neoscope-plugin-converter -p neoscope-plugin-window \
    -p neoscope-plugin-audio -p neoscope-plugin-theme -p neoscope-plugin-commandline \
    -p neoscope-plugin-qmlslot-demo -p neoscope-plugin-color -p neoscope-plugin-tmux \
    -p neoscope-plugin-clipboard
  mkdir -p "$TMP/prebuilt/bin" "$TMP/prebuilt/lib/neoscope" "$TMP/prebuilt/share/neoscope/ui" "$TMP/prebuilt/share/neoscope/colorschemes" "$TMP/prebuilt/share/neoscope/extras" "$TMP/prebuilt/share/neoscope/systemd/user"
  cp rs/target/release/neoscope "$TMP/prebuilt/lib/neoscope/"
  cp rs/target/release/neoscope-gui "$TMP/prebuilt/lib/neoscope/"
  cp -R assets/ui/. "$TMP/prebuilt/share/neoscope/ui/"
  cp -R assets/colorschemes/. "$TMP/prebuilt/share/neoscope/colorschemes/"
  cp assets/config.json "$TMP/prebuilt/share/neoscope/config.json"
  cp -R extras/. "$TMP/prebuilt/share/neoscope/extras/"
  cp -R assets/systemd/user/. "$TMP/prebuilt/share/neoscope/systemd/user/"
  for bin in calculator google youtube emoji converter window audio theme commandline qmlslot-demo color tmux clipboard; do
    if [ -f "rs/target/release/$bin" ]; then
      for dir in "$TMP"/prebuilt/share/neoscope/extras/*/; do
        id="$(basename "$dir")"
        if [ "$id" = "$bin" ]; then install -m 0755 "rs/target/release/$bin" "$dir/$bin"; fi
      done
    fi
  done
  install_from_dir "$TMP/prebuilt"
}

case "$MODE" in
  prebuilt)
    install_system_deps runtime
    try_prebuilt || { echo "Prebuilt tarball not available." >&2; exit 1; }
    ;;
  source)
    build_from_source
    ;;
  auto)
    if try_prebuilt; then
      install_system_deps runtime
    else
      echo "==> Prebuilt not found, falling back to source build"
      build_from_source
    fi
    ;;
  *) echo "Unknown NEOSCOPE_MODE: $MODE" >&2; exit 2 ;;
esac

echo ""
echo "==> Starting neoscope daemon"
if command -v systemctl >/dev/null 2>&1 && systemctl --user is-enabled --quiet neoscope.service 2>/dev/null; then
  echo "    systemd user service is enabled; starting via systemctl"
  systemctl --user start neoscope.service >/dev/null 2>&1 || true
else
  if "$BIN_DIR/neoscope" daemon >/dev/null 2>&1 & then
    disown || true
    echo "    daemon started"
  else
    echo "    could not auto-start daemon (you can run: neoscope daemon)"
  fi
fi

echo ""
echo "==> Neoscope installed"
echo "Run: neoscope-gui"
echo "Tip: Bind it to a shortcut for easy access."
echo "Optional (systemd user service):"
echo "  systemctl --user enable --now neoscope.service"
