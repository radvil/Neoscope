#!/usr/bin/env bash
# Neoscope release helper — one command to validate, bump, build, tag, push,
# then wait for the GitHub workflow and verify the published release.
#
# Usage:
#   ./scripts/release.sh <version> [--no-push] [--dry-run] [--skip-workflow-check]
#   ./scripts/release vX.Y.Z            (wrapper, same thing)
#
# Example:
#   ./scripts/release.sh 1.1.0
#   ./scripts/release.sh v1.1.0 --no-push
#
# Pushing the v<version> tag triggers .github/workflows/release.yml, which
# runs the same fmt/clippy/test gates, builds, and publishes the GitHub
# Release tarball + checksum. This script polls that workflow run to
# completion and verifies the release assets exist before reporting
# success; a failed or missing workflow fails the release locally.
#
# Env:
#   GITHUB_TOKEN                  Optional; raises GitHub API rate limits
#   RELEASE_WORKFLOW_TIMEOUT      Seconds to wait for workflow+release (default 1800)
#   RELEASE_POLL_INTERVAL         Seconds between API polls (default 20)
#   RELEASE_REPO                  OWNER/REPO override (default: from origin remote)

set -euo pipefail

DRY_RUN=0
PUSH=1
SKIP_WORKFLOW_CHECK=0
VERSION=""

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --no-push) PUSH=0 ;;
    --push) PUSH=1 ;;
    --skip-workflow-check) SKIP_WORKFLOW_CHECK=1 ;;
    -h|--help)
      echo "Usage: $0 <version> [--no-push] [--dry-run] [--skip-workflow-check]"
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

fail() { echo "error: $*" >&2; exit 1; }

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
  if [ "$PUSH" -eq 1 ] && [ "$SKIP_WORKFLOW_CHECK" -eq 0 ]; then
    for tool in curl python3; do
      command -v "$tool" >/dev/null 2>&1 || fail "$tool is required to verify the GitHub workflow (or pass --skip-workflow-check)"
    done
  fi
fi

echo "Release v$VERSION on branch '$BRANCH' (dry-run=$DRY_RUN push=$PUSH)"

# Bump version across workspace, installer, RPM spec, and user-facing docs,
# then verify every location actually picked the new version up — a silent sed
# no-op (format drift) must abort here, not ship a tarball whose curl-install
# default, docs, or `upgrade` version disagrees with the tag.
if [ "$DRY_RUN" -eq 1 ]; then
  echo "+ bump rs/Cargo.toml workspace version to $VERSION"
  echo "+ bump install.sh NEOSCOPE_VERSION default and header examples to $VERSION"
  echo "+ bump packaging/rpm/neoscope.spec Version to $VERSION"
  echo "+ bump README.md versioned install/release URLs to v$VERSION"
else
  sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" rs/Cargo.toml
  sed -i "s/NEOSCOPE_VERSION:-[0-9.]*/NEOSCOPE_VERSION:-$VERSION/" install.sh
  sed -i "s#raw.githubusercontent.com/radvil/Neoscope/v[0-9][0-9A-Za-z.-]*/install.sh#raw.githubusercontent.com/radvil/Neoscope/v$VERSION/install.sh#g" install.sh
  sed -i "s/^Version:[[:space:]]*.*/Version:        $VERSION/" packaging/rpm/neoscope.spec
  sed -i "s#radvil/Neoscope/v[0-9][0-9A-Za-z.-]*/install.sh#radvil/Neoscope/v$VERSION/install.sh#g" README.md
  sed -i "s#releases/download/v[0-9][0-9A-Za-z.-]*/neoscope-v[0-9][0-9A-Za-z.-]*-linux-x86_64.tar.gz#releases/download/v$VERSION/neoscope-v$VERSION-linux-x86_64.tar.gz#g" README.md
  sed -i "s#NEOSCOPE_TARBALL=/path/to/neoscope-v[0-9][0-9A-Za-z.-]*-linux-x86_64.tar.gz#NEOSCOPE_TARBALL=/path/to/neoscope-v$VERSION-linux-x86_64.tar.gz#g" README.md

  grep -q "^version = \"$VERSION\"" rs/Cargo.toml \
    || fail "rs/Cargo.toml workspace version was not bumped to $VERSION (pattern drift?)"
  grep -q "NEOSCOPE_VERSION:-$VERSION" install.sh \
    || fail "install.sh NEOSCOPE_VERSION default was not bumped to $VERSION (pattern drift?)"
  grep -q "radvil/Neoscope/v$VERSION/install.sh" install.sh \
    || fail "install.sh header install URL was not bumped to v$VERSION (pattern drift?)"
  grep -q "^Version:[[:space:]]*$VERSION" packaging/rpm/neoscope.spec \
    || fail "packaging/rpm/neoscope.spec Version was not bumped to $VERSION (pattern drift?)"
  grep -q "radvil/Neoscope/v$VERSION/install.sh" README.md \
    || fail "README.md install URL was not bumped to v$VERSION (pattern drift?)"
  grep -q "releases/download/v$VERSION/neoscope-v$VERSION-linux-x86_64.tar.gz" README.md \
    || fail "README.md release tarball URL was not bumped to v$VERSION (pattern drift?)"
  echo "Version $VERSION verified in Cargo.toml, install.sh, neoscope.spec, and README.md"
fi

# Checks & release build — identical gates run by .github/workflows/release.yml
run cargo fmt --manifest-path rs/Cargo.toml --all -- --check
run cargo clippy --manifest-path rs/Cargo.toml --workspace -- -D warnings
run cargo test --manifest-path rs/Cargo.toml --workspace
run cargo build --manifest-path rs/Cargo.toml --release --workspace

run git add -A
run git commit -m "release: v$VERSION"
run git tag -a "v$VERSION" -m "v$VERSION"

# Poll the workflow run for this tag's commit until it completes, then
# verify the published GitHub Release carries the expected assets.
wait_for_workflow() {
  local repo_slug remote_url sha
  repo_slug="${RELEASE_REPO:-}"
  if [ -z "$repo_slug" ]; then
    remote_url=$(git remote get-url origin 2>/dev/null || true)
    repo_slug=$(printf %s "$remote_url" | sed -E 's#(git@github\.com:|https://github\.com/)##; s#\.git$##')
  fi
  case "$repo_slug" in
    */*) ;;
    *) repo_slug="radvil/Neoscope" ;;
  esac
  sha=$(git rev-list -n 1 "v$VERSION")
  echo "Waiting for GitHub workflow (commit $sha, repo $repo_slug)..."
  python3 - \
    "${RELEASE_API_BASE:-https://api.github.com}" \
    "$repo_slug" \
    "$sha" \
    "$VERSION" \
    "${RELEASE_WORKFLOW_TIMEOUT:-1800}" \
    "${RELEASE_POLL_INTERVAL:-20}" \
    "${GITHUB_TOKEN:-}" <<'PY'
import json, sys, time, urllib.error, urllib.request

api, repo, sha, version, timeout_s, interval_s, token = sys.argv[1:8]
timeout_s, interval_s = int(timeout_s), max(1, int(interval_s))
tarball = f"neoscope-{version}-linux-x86_64.tar.gz"
expected = {tarball, tarball + ".sha256"}
deadline = time.time() + timeout_s

def get(path):
    req = urllib.request.Request(
        api.rstrip("/") + path,
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "neoscope-release-script",
            **({"Authorization": f"Bearer {token}"} if token else {}),
        },
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.load(resp)

def poll_until(desc, fn):
    while time.time() < deadline:
        try:
            result = fn()
        except urllib.error.HTTPError as e:
            if e.code != 404:
                raise
            result = None
        if result is not None:
            return result
        print(f"  {desc}: waiting ({max(0, int(deadline - time.time()))}s left)", flush=True)
        time.sleep(interval_s)
    return None

def find_run():
    data = get(f"/repos/{repo}/actions/workflows/release.yml/runs?head_sha={sha}&per_page=5")
    runs = [r for r in data.get("workflow_runs", []) if r.get("head_sha") == sha]
    if not runs:
        return None
    run = runs[0]
    # Keep polling while the run exists but has not completed yet.
    if run.get("status") != "completed":
        return None
    return run

run = poll_until("workflow run", find_run)
if run is None:
    print(f"Timed out after {timeout_s}s waiting for the workflow run for {sha}", file=sys.stderr)
    print(f"Check: https://github.com/{repo}/actions", file=sys.stderr)
    sys.exit(1)
if run.get("conclusion") != "success":
    print(f"Workflow failed: status={run.get('status')} conclusion={run.get('conclusion')}", file=sys.stderr)
    print(f"Run: {run.get('html_url')}", file=sys.stderr)
    sys.exit(1)
print(f"Workflow succeeded: {run.get('html_url')}")

def find_release():
    rel = get(f"/repos/{repo}/releases/tags/v{version}")
    names = {a.get("name") for a in rel.get("assets", [])}
    if not expected.issubset(names):
        return None
    return rel

rel = poll_until("release assets", find_release)
if rel is None:
    print("Workflow succeeded but the GitHub Release assets never appeared.", file=sys.stderr)
    print(f"Check: https://github.com/{repo}/releases/tag/v{version}", file=sys.stderr)
    sys.exit(1)
print(f"Release verified: {rel.get('html_url')}")
for name in sorted(expected):
    print(f"  asset: {name}")
PY
}

if [ "$PUSH" -eq 1 ]; then
  run git push origin "$BRANCH"
  run git push origin "v$VERSION"
  if [ "$SKIP_WORKFLOW_CHECK" -eq 1 ]; then
    echo "Pushed v$VERSION (--skip-workflow-check: workflow not verified)."
  elif [ "$DRY_RUN" -eq 1 ]; then
    echo "+ would poll GitHub workflow for v$VERSION and verify release assets"
  else
    if ! wait_for_workflow; then
      echo "GitHub workflow/release verification FAILED for v$VERSION." >&2
      echo "Actions: https://github.com/radvil/Neoscope/actions" >&2
      exit 1
    fi
  fi
  echo "Pushed v$VERSION. GitHub Actions built and published the release:"
  echo "  Actions: https://github.com/radvil/Neoscope/actions"
  echo "  Release: https://github.com/radvil/Neoscope/releases/tag/v$VERSION"
else
  echo "Local release v$VERSION prepared (not pushed)."
  echo "Push later with: git push origin $BRANCH && git push origin v$VERSION"
fi

echo "Install (curl):  NEOSCOPE_VERSION=$VERSION bash <(curl -fsSL https://raw.githubusercontent.com/radvil/Neoscope/v$VERSION/install.sh)"
echo "Upgrade:         neoscope upgrade"
