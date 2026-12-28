#!/usr/bin/env bash
# Neoscope release helper.
#
# Usage:
#   ./scripts/release.sh 1.0.0 [--dry-run] [--push]
#
# Default: local checks + version bump + commit + local tag (no push).
# Use --push after remote is configured.

set -euo pipefail

DRY_RUN=0
PUSH=0
VERSION=""

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --push) PUSH=1 ;;
    -h|--help)
      echo "Usage: $0 <version> [--dry-run] [--push]"
      exit 0
      ;;
    -*) echo "Unknown option: $arg" >&2; exit 2 ;;
    *)
      if [ -n "$VERSION" ]; then echo "Unexpected arg: $arg" >&2; exit 2; fi
      VERSION="$arg"
      ;;
  esac
done

[ -n "$VERSION" ] || { echo "Version required, e.g. $0 1.0.0" >&2; exit 2; }

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(dirname -- "$SCRIPT_DIR")
cd "$REPO_ROOT"

run() { printf '+ %s\n' "$*"; if [ "$DRY_RUN" -eq 0 ]; then "$@"; fi; }

echo "Release v$VERSION (dry-run=$DRY_RUN push=$PUSH)"

# Bump version
if [ "$DRY_RUN" -eq 1 ]; then
  echo "+ bump rs/Cargo.toml workspace version to $VERSION"
  echo "+ bump install.sh NEOSCOPE_VERSION default to $VERSION"
else
  sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" rs/Cargo.toml
  sed -i "s/NEOSCOPE_VERSION:-[0-9.]*/NEOSCOPE_VERSION:-$VERSION/" install.sh
fi

# Checks
run cargo fmt --manifest-path rs/Cargo.toml --all -- --check
run cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
run cargo build --manifest-path rs/Cargo.toml --release -p neoscope -p neoscope-gui \
  -p neoscope-plugin-calculator -p neoscope-plugin-google -p neoscope-plugin-youtube \
  -p neoscope-plugin-emoji -p neoscope-plugin-converter -p neoscope-plugin-window \
  -p neoscope-plugin-audio -p neoscope-plugin-theme -p neoscope-plugin-commandline \
  -p neoscope-plugin-qmlslot-demo -p neoscope-plugin-color -p neoscope-plugin-tmux \
  -p neoscope-plugin-clipboard

run git add -A
run git commit -m "release: v$VERSION"
run git tag -a "v$VERSION" -m "v$VERSION"

if [ "$PUSH" -eq 1 ]; then
  run git push origin main
  run git push origin "v$VERSION"
else
  echo "Local release prepared (no push). Run with --push after remote is configured."
fi
