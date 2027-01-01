#!/usr/bin/env bash
# Verify a Neoscope prebuilt tarball on a clean Linux system (target: Nobara/Fedora).
# Usage:
#   scripts/verify-tarball.sh /path/to/neoscope-vX.Y.Z-linux-x86_64.tar.gz
#
# Optional:
#   NEOSCOPE_EXPECT_VERSION=1.0.0 scripts/verify-tarball.sh <tarball>

set -euo pipefail

TARBALL="${1:-}"
if [ -z "$TARBALL" ]; then
  echo "Usage: $0 /path/to/neoscope-vX.Y.Z-linux-x86_64.tar.gz" >&2
  exit 2
fi
if [ ! -f "$TARBALL" ]; then
  echo "Tarball not found: $TARBALL" >&2
  exit 2
fi

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing required command: $1" >&2; exit 1; }; }
pass() { echo "[PASS] $*"; }
warn() { echo "[WARN] $*"; }
fail() { echo "[FAIL] $*" >&2; exit 1; }

need tar
need find

TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

echo "==> Neoscope tarball verification"
echo "tarball: $TARBALL"

# Checksum (if sidecar exists)
if [ -f "${TARBALL}.sha256" ]; then
  need sha256sum
  (cd "$(dirname "$TARBALL")" && sha256sum -c "$(basename "$TARBALL").sha256") || fail "checksum mismatch"
  pass "sha256 checksum"
else
  warn "no .sha256 sidecar found (skip checksum)"
fi

echo "==> Extracting"
mkdir -p "$TMP/extract"
tar -xzf "$TARBALL" -C "$TMP/extract"
ROOT="$(find "$TMP/extract" -mindepth 1 -maxdepth 1 -type d | head -n1)"
[ -n "$ROOT" ] || fail "tarball did not contain a root directory"
pass "tarball extracts"

echo "==> Layout checks"
for p in \
  bin/neoscope \
  bin/neoscope-gui \
  lib/neoscope/neoscope \
  lib/neoscope/neoscope-gui \
  share/neoscope/config.json \
  share/neoscope/ui/Main.qml \
  share/neoscope/colorschemes \
  share/neoscope/builtin \
  share/neoscope/systemd/user/neoscope.service; do
  [ -e "$ROOT/$p" ] || fail "missing expected path: $p"
done
pass "expected layout present"

[ -x "$ROOT/bin/neoscope" ] || fail "bin/neoscope not executable"
[ -x "$ROOT/bin/neoscope-gui" ] || fail "bin/neoscope-gui not executable"
pass "entrypoints executable"

echo "==> CLI smoke"
"$ROOT/bin/neoscope" >/dev/null 2>&1 && pass "neoscope (no args) runs" || warn "neoscope (no args) returned non-zero"
"$ROOT/bin/neoscope" daemon status >/dev/null 2>&1 && warn "neoscope daemon status unexpectedly succeeded without daemon" || pass "neoscope daemon status fails cleanly without daemon (expected)"

if [ -n "${NEOSCOPE_EXPECT_VERSION:-}" ]; then
  # Best-effort: version is not printed by CLI yet; just check tarball name.
  echo "$TARBALL" | grep -F "$NEOSCOPE_EXPECT_VERSION" >/dev/null && pass "tarball name contains expected version $NEOSCOPE_EXPECT_VERSION" || warn "tarball name does not contain expected version $NEOSCOPE_EXPECT_VERSION"
fi

echo "==> Dynamic library check (best effort)"
if command -v ldd >/dev/null 2>&1; then
  if ldd "$ROOT/lib/neoscope/neoscope" | grep "not found" >/dev/null 2>&1; then
    ldd "$ROOT/lib/neoscope/neoscope" || true
    fail "neoscope has missing shared libraries"
  fi
  if ldd "$ROOT/lib/neoscope/neoscope-gui" | grep "not found" >/dev/null 2>&1; then
    ldd "$ROOT/lib/neoscope/neoscope-gui" || true
    fail "neoscope-gui has missing shared libraries"
  fi
  pass "no missing shared libraries detected by ldd"
else
  warn "ldd not available; skipped shared-library check"
fi

echo "==> Manual smoke checklist (run on clean Nobara)"
cat <<'CHECKLIST'
[ ] Install: NEOSCOPE_TARBALL=<tarball> bash ./install.sh
[ ] Daemon: neoscope daemon status returns ok after daemon start (or systemctl --user start neoscope.service)
[ ] GUI: neoscope-gui opens, search works, Esc hides
[ ] Plugins: /emoji, /theme, color/converter/calculator show results (builtin); extras only after `neoscope plugin install`
[ ] Web search: no app match shows Google/Wikipedia/Brave rows; Tab/Shift+Tab cycles provider and the search-bar icon follows
[ ] Position: Ctrl+J/Ctrl+K moves the panel live (clamped, no wrap); position persists after a submitted query, not after Esc
[ ] Alt+N (experimental): opens the selected app on virtual desktop N; openAppOnDesktop: false disables it
[ ] Extras spot-checks (when installed): /cmd toggle-night-light toggles KDE Night Light; /ssh Enter runs ssh-add (askpass prompt); /theme Alt+Enter on a lovi row also runs lovi-theme apply
[ ] Service: systemctl --user enable --now neoscope.service; restart works
[ ] Config: ~/.config/neoscope/config.json created/migrated as expected; no writes to data dir
CHECKLIST

echo "==> Automated checks complete"
