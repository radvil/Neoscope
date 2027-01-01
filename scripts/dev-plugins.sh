#!/usr/bin/env sh
set -eu

# Builds Rust plugin binaries and copies them into ./builtin/<id>/ or ./extras/<id>/.
# Dev convenience only (no sudo). Optionally installs to ~/.config/neoscope/plugins/.
#
# Usage:
#   scripts/dev-plugins.sh                # debug build + copy into ./builtin and ./extras
#   scripts/dev-plugins.sh --release      # release build
#   scripts/dev-plugins.sh --install-user # also copy builtin/* and extras/* into ~/.config/neoscope/plugins/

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
PKG_FLAGS=""
for cargo_toml in "$ROOT"/rs/plugins/*/Cargo.toml; do
  [ -f "$cargo_toml" ] || continue
  pkg_name="$(sed -n 's/^name[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$cargo_toml" | head -n 1)"
  [ -n "$pkg_name" ] && PKG_FLAGS="$PKG_FLAGS -p $pkg_name"
done
# shellcheck disable=SC2086
cargo build --manifest-path "$MANIFEST" $PKG_FLAGS $CARGO_ARGS

echo "== copy binaries into builtin/extras =="
for manifest in "$ROOT"/builtin/*/plugin.json "$ROOT"/extras/*/plugin.json; do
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
  echo "copied $id -> src/$id/$exec_name"
done

if [ "$INSTALL_USER" = "1" ]; then
  dest="${XDG_CONFIG_HOME:-$HOME/.config}/neoscope/plugins"
  mkdir -p "$dest"
  echo "== install plugins into $dest =="
  for dir in "$ROOT"/builtin/* "$ROOT"/extras/*; do
    [ -d "$dir" ] || continue
    id="$(basename -- "$dir")"
    rm -rf "$dest/$id"
    cp -R "$dir" "$dest/$id"
    echo "installed $id -> $dest/$id"
  done
fi

echo "ok"
