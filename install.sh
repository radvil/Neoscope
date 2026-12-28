#!/usr/bin/env bash
# Neoscope installer (user-local, no sudo).
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/<OWNER>/<REPO>/v1.0.0/install.sh | bash
#
# Env:
#   NEOSCOPE_VERSION   Version to install (default: 1.0.0)
#   NEOSCOPE_REPO      GitHub OWNER/REPO (default: REPLACE_WITH_OWNER/REPO)
#   NEOSCOPE_PREFIX    Install prefix (default: ~/.local)
#   NEOSCOPE_NO_BUILD  If set to 1, skip cargo build (expects binaries already built)

set -euo pipefail

VERSION="${NEOSCOPE_VERSION:-1.0.0}"
REPO="${NEOSCOPE_REPO:-REPLACE_WITH_OWNER/REPO}"
PREFIX="${NEOSCOPE_PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
LIB_DIR="$PREFIX/lib/neoscope"
SHARE_DIR="$PREFIX/share/neoscope"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing required command: $1" >&2; exit 1; }; }

echo "==> Neoscope v${VERSION} installer"
echo "    repo:   $REPO"
echo "    prefix: $PREFIX"

need curl
need tar
need cargo

TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

ARCHIVE_URL="https://github.com/${REPO}/archive/refs/tags/v${VERSION}.tar.gz"
echo "==> Downloading source archive: $ARCHIVE_URL"
curl -fsSL "$ARCHIVE_URL" -o "$TMP/neoscope.tar.gz"
mkdir -p "$TMP/src"
tar -xzf "$TMP/neoscope.tar.gz" -C "$TMP/src" --strip-components=1
cd "$TMP/src"

if [ "${NEOSCOPE_NO_BUILD:-0}" != "1" ]; then
  echo "==> Building release binaries (requires Qt6 dev packages + Rust toolchain)"
  cargo build --manifest-path rs/Cargo.toml --release -p neoscope -p neoscope-gui \
    -p neoscope-plugin-calculator -p neoscope-plugin-google -p neoscope-plugin-youtube \
    -p neoscope-plugin-emoji -p neoscope-plugin-converter -p neoscope-plugin-window \
    -p neoscope-plugin-audio -p neoscope-plugin-theme -p neoscope-plugin-commandline \
    -p neoscope-plugin-qmlslot-demo -p neoscope-plugin-color -p neoscope-plugin-tmux \
    -p neoscope-plugin-clipboard
fi

echo "==> Installing files"
mkdir -p "$BIN_DIR" "$LIB_DIR" "$SHARE_DIR/ui" "$SHARE_DIR/colorschemes" "$SHARE_DIR/extras"

install -m 0755 rs/target/release/neoscope "$LIB_DIR/neoscope"
install -m 0755 rs/target/release/neoscope-gui "$LIB_DIR/neoscope-gui"

# Ship default assets
cp -R src/ui/. "$SHARE_DIR/ui/"
cp -R src/colorschemes/. "$SHARE_DIR/colorschemes/"
cp src/config.json "$SHARE_DIR/config.json"

# Ship extras (manifests/assets + built plugin executables)
cp -R extras/. "$SHARE_DIR/extras/"
for bin in calculator google youtube emoji converter window audio theme commandline qmlslot-demo color tmux clipboard; do
  if [ -f "rs/target/release/$bin" ]; then
    # copy into matching extras/<id>/ when folder exists
    for dir in "$SHARE_DIR"/extras/*/; do
      id="$(basename "$dir")"
      if [ "$id" = "$bin" ]; then
        install -m 0755 "rs/target/release/$bin" "$dir/$bin"
      fi
    done
  fi
done

# Wrappers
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

echo "==> Installed"
echo "  $BIN_DIR/neoscope"
echo "  $BIN_DIR/neoscope-gui"
echo "  $SHARE_DIR/"
echo ""
echo "Next steps:"
echo "  1) Ensure $BIN_DIR is in PATH"
echo "  2) Run: neoscope daemon"
echo "  3) Run: neoscope-gui"
echo "  4) Optional: copy extras into ~/.config/neoscope/plugins for user overrides"
