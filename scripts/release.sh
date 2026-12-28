#!/usr/bin/env bash
# Neoscope release helper — one command to validate, bump, build, tag, and push.
#
# Usage:
#   ./scripts/release.sh <version> [--no-push] [--dry-run]
#
# Example:
#   ./scripts/release.sh 1.1.0
#   ./scripts/release.sh v1.1.0 --no-push
#
# Pushing the v<version> tag triggers .github/workflows/release.yml to build
# and publish the GitHub Release tarball + checksum.

set -euo pipefail

DRY_RUN=0
PUSH=1
VERSION=""

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --no-push) PUSH=0 ;;
    --push) PUSH=1 ;;
    -h|--help)
      echo "Usage: $0 <version> [--no-push] [--dry-run]"
      exit 0
      ;;
    -*) echo "Unknown option: $arg" >&2; exit 2 ;;
    *)
      if [ -n "$VERSION" ]; then echo "Unexpected arg: $arg" >&2; exit 2; fi
      VERSION="${arg#v}"
      ;;
  esac
done

[ -n "$VERSION" ] || { echo "Version required, e.g. $0 1.1.0" >&2; exit 2; }
if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid version '$VERSION' (expected e.g. 1.1.0)" >&2
  exit 2
fi

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(dirname -- "$SCRIPT_DIR")
cd "$REPO_ROOT"

run() { printf '+ %s\n' "$*"; if [ "$DRY_RUN" -eq 0 ]; then "$@"; fi; }

BRANCH=$(git rev-parse --abbrev-ref HEAD)
if [ "$DRY_RUN" -eq 0 ]; then
  if [ -n "$(git status --porcelain)" ]; then
    echo "Working tree is not clean. Commit or stash changes before releasing." >&2
    exit 1
  fi
  if git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null; then
    echo "Tag v$VERSION already exists." >&2
    exit 1
  fi
fi

echo "Release v$VERSION on branch '$BRANCH' (dry-run=$DRY_RUN push=$PUSH)"

# Bump version across workspace, installer, and RPM spec
if [ "$DRY_RUN" -eq 1 ]; then
  echo "+ bump rs/Cargo.toml workspace version to $VERSION"
  echo "+ bump install.sh NEOSCOPE_VERSION default to $VERSION"
  echo "+ bump packaging/rpm/neoscope.spec Version to $VERSION"
else
  sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" rs/Cargo.toml
  sed -i "s/NEOSCOPE_VERSION:-[0-9.]*/NEOSCOPE_VERSION:-$VERSION/" install.sh
  sed -i "s/^Version:[[:space:]]*.*/Version:        $VERSION/" packaging/rpm/neoscope.spec
fi

# Checks & release build
run cargo fmt --manifest-path rs/Cargo.toml --all -- --check
run cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
run cargo test --manifest-path rs/Cargo.toml --workspace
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
  run git push origin "$BRANCH"
  run git push origin "v$VERSION"
  echo "Pushed v$VERSION. GitHub Actions will build and publish the release:"
  echo "  Actions: https://github.com/radvil/Neoscope/actions"
  echo "  Release: https://github.com/radvil/Neoscope/releases/tag/v$VERSION"
else
  echo "Local release v$VERSION prepared (not pushed)."
  echo "Push later with: git push origin $BRANCH && git push origin v$VERSION"
fi
