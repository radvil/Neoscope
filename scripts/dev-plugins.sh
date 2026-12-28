#!/usr/bin/env sh
set -eu

# Builds Rust plugin binaries and copies them into ./extras/<id>/.
# Dev convenience only (no sudo). Optionally installs to ~/.config/neoscope/plugins/.
#
# Usage:
#   scripts/dev-plugins.sh                # debug build + copy into ./extras
#   scripts/dev-plugins.sh --release      # release build
#   scripts/dev-plugins.sh --install-user # also copy extras/* into ~/.config/neoscope/plugins/

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
MANIFEST="$ROOT/rs/Cargo.toml"
TARGET_DIR="$ROOT/rs/target"
PROFILE="debug"
INSTALL_USER=0

for arg in "$@"; do
  case "$arg" in
    --release) PROFILE="release" ;;
    --install-user) INSTALL_USER=1 ;;
    -h|--help)
      sed -n '1,20p' "$0"
      exit 0
      ;;
    *)
      echo "unknown arg: $arg" >&2
      exit 2
      ;;
  esac
done

if [ "$PROFILE" = "release" ]; then
  CARGO_ARGS="--release"
else
  CARGO_ARGS=""
fi

echo "== build plugin crates =="
# Build known plugin crates in workspace (add new ones here as they are ported).
cargo build --manifest-path "$MANIFEST" -p neoscope-plugin-calculator -p neoscope-plugin-google -p neoscope-plugin-youtube -p neoscope-plugin-emoji -p neoscope-plugin-converter -p neoscope-plugin-window -p neoscope-plugin-audio -p neoscope-plugin-theme -p neoscope-plugin-commandline -p neoscope-plugin-qmlslot-demo -p neoscope-plugin-color -p neoscope-plugin-tmux -p neoscope-plugin-clipboard $CARGO_ARGS

echo "== copy binaries into extras =="
for manifest in "$ROOT"/extras/*/plugin.json; do
  [ -f "$manifest" ] || continue
  dir="$(dirname -- "$manifest")"
  id="$(basename -- "$dir")"
  exec_name="$(sed -n 's/.*"exec"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -n 1)"
  if [ -z "$exec_name" ]; then
    echo "skip $id: no exec"
    continue
  fi
  src="$TARGET_DIR/$PROFILE/$exec_name"
  if [ ! -f "$src" ]; then
    echo "skip $id: missing built binary $src" >&2
    continue
  fi
  cp -f "$src" "$dir/$exec_name"
  chmod +x "$dir/$exec_name"
  echo "copied $id -> extras/$id/$exec_name"
done

if [ "$INSTALL_USER" = "1" ]; then
  dest="${XDG_CONFIG_HOME:-$HOME/.config}/neoscope/plugins"
  mkdir -p "$dest"
  echo "== install extras into $dest =="
  for dir in "$ROOT"/extras/*; do
    [ -d "$dir" ] || continue
    id="$(basename -- "$dir")"
    rm -rf "$dest/$id"
    cp -R "$dir" "$dest/$id"
    echo "installed $id -> $dest/$id"
  done
fi

echo "ok"
