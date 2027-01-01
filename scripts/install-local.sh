#!/usr/bin/env bash
# Build and install Neoscope from this working tree into the local prefix
# (~/.local by default): daemon + GUI + assets + builtin plugins. Extras are
# opt-in via --extras.
#
# Safe to run while the installed daemon/GUI are active: it stops them first,
# replaces the files, then starts the daemon again.
#
# Usage:
#   ./scripts/install-local.sh --extras=none
#   ./scripts/install-local.sh --extras=all
#   ./scripts/install-local.sh --extras=tmux,window
#   ./scripts/install-local.sh --extras=tmux --extras=window --dry-run
#   NEOSCOPE_PREFIX=/custom/prefix ./scripts/install-local.sh
#
# Options:
#   --extras=<spec>   Install extras plugins in addition to builtin ones.
#                     <spec> is `all`, `none`, or a comma-separated list of
#                     plugin names (repeatable).
#   --dry-run         Print what would happen without changing anything.
#   -h, --help        Show this help.
#
# Plugins are installed to:
#   builtin: $PREFIX/share/neoscope/builtin/<id>/
#   extras:  $PREFIX/share/neoscope/extras/<id>/

set -euo pipefail

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(dirname -- "$SCRIPT_DIR")
cd "$REPO_ROOT"

PREFIX="${NEOSCOPE_PREFIX:-$HOME/.local}"
LIB_DIR="$PREFIX/lib/neoscope"
SHARE_DIR="$PREFIX/share/neoscope"
UI_DIR="$SHARE_DIR/ui"
COLORSCHEMES_DIR="$SHARE_DIR/colorschemes"
BUILTIN_DIR="$SHARE_DIR/builtin"
EXTRAS_DIR="$SHARE_DIR/extras"
DAEMON_LOG="/tmp/neoscope-daemon.log"

# --- colored badges ---------------------------------------------------------
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
  C_INFO=$'\033[1;36m'
  C_SUCCESS=$'\033[1;32m'
  C_WARN=$'\033[1;33m'
  C_ERROR=$'\033[1;31m'
  C_DIM=$'\033[2m'
  C_RESET=$'\033[0m'
else
  C_INFO=''
  C_SUCCESS=''
  C_WARN=''
  C_ERROR=''
  C_DIM=''
  C_RESET=''
fi

info()    { printf '  %sINFO%s    %s\n' "$C_INFO" "$C_RESET" "$*"; }
success() { printf '  %sSUCCESS%s %s\n' "$C_SUCCESS" "$C_RESET" "$*"; }
warn()    { printf '  %sWARN%s    %s\n' "$C_WARN" "$C_RESET" "$*" >&2; }
error()   { printf '  %sERROR%s   %s\n' "$C_ERROR" "$C_RESET" "$*" >&2; }
dim()     { printf '%s%s%s' "$C_DIM" "$*" "$C_RESET"; }

usage() {
  cat <<EOF
Build and install Neoscope from this working tree into the local prefix.

Usage:
  $0 [--extras=<spec>]... [--dry-run]
  $0 --help

Options:
  --extras=<spec>   Extras plugins to install in addition to builtin ones.
                    <spec> is "all", "none", or a comma-separated list of
                    plugin names. May be repeated.
  --dry-run         Print what would happen; change nothing.
  -h, --help        Show this help.

Environment:
  NEOSCOPE_PREFIX   Install prefix (default: ~/.local)

Installs:
  $PREFIX/lib/neoscope/neoscope{,-gui}
  $SHARE_DIR/{ui,colorschemes,config.json,builtin,extras}
EOF
}

# --- argument parsing -------------------------------------------------------
DRY_RUN=0
EXTRAS_SPECS=()
SHOW_HELP=0

if [ "$#" -eq 0 ]; then
  SHOW_HELP=1
fi

while [ "$#" -gt 0 ]; do
  arg="$1"
  case "$arg" in
    -h|--help)
      SHOW_HELP=1
      ;;
    --dry-run)
      DRY_RUN=1
      ;;
    --extras=*)
      EXTRAS_SPECS+=("${arg#--extras=}")
      ;;
    --extras)
      if [ "$#" -lt 2 ]; then
        error "--extras requires a value (e.g. --extras=all or --extras=tmux,window)"
        exit 2
      fi
      shift
      EXTRAS_SPECS+=("$1")
      ;;
    *)
      error "unknown option: $arg"
      printf '  Try: %s --help\n' "$(dim "$0")" >&2
      exit 2
      ;;
  esac
  shift
done

if [ "$SHOW_HELP" -eq 1 ]; then
  usage
  exit 0
fi

# --- resolve builtin/extras plugin sets -------------------------------------
plugin_dirs() { # $1 = builtin|extras
  local base="$1"
  local d
  for d in "$base"/*/plugin.json; do
    [ -f "$d" ] || continue
    basename -- "$(dirname -- "$d")"
  done
}

mapfile -t BUILTIN_NAMES < <(plugin_dirs builtin)
mapfile -t AVAILABLE_EXTRAS < <(plugin_dirs extras)

EXTRAS_NAMES=()
for spec in "${EXTRAS_SPECS[@]}"; do
  spec="${spec//,/ }"
  for name in $spec; do
    [ -n "$name" ] || continue
    if [ "$name" = "none" ]; then
      continue
    fi
    if [ "$name" = "all" ]; then
      for e in "${AVAILABLE_EXTRAS[@]}"; do
        EXTRAS_NAMES+=("$e")
      done
      continue
    fi
    if [ ! -f "extras/$name/plugin.json" ]; then
      if [ -f "builtin/$name/plugin.json" ]; then
        error "'$name' is a builtin plugin (always installed); remove it from --extras"
      else
        error "unknown extras plugin: '$name'"
        printf '  available extras: %s\n' "$(dim "${AVAILABLE_EXTRAS[*]:-none}")" >&2
      fi
      exit 2
    fi
    EXTRAS_NAMES+=("$name")
  done
done

# Deduplicate extras while keeping order.
if [ "${#EXTRAS_NAMES[@]}" -gt 0 ]; then
  dedup=()
  for name in "${EXTRAS_NAMES[@]}"; do
    skip=0
    for seen in "${dedup[@]:-}"; do
      if [ "$seen" = "$name" ]; then
        skip=1
        break
      fi
    done
    if [ "$skip" -eq 0 ]; then
      dedup+=("$name")
    fi
  done
  EXTRAS_NAMES=("${dedup[@]}")
fi

crate_package() { # $1 = plugin id; prints cargo package name if a crate exists
  local toml="rs/plugins/$1/Cargo.toml"
  [ -f "$toml" ] || return 1
  sed -n 's/^name[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$toml" | head -n 1
}

PLUGIN_NAMES=("${BUILTIN_NAMES[@]}" "${EXTRAS_NAMES[@]}")
PKG_ARGS=(-p neoscope -p neoscope-gui)
for name in "${PLUGIN_NAMES[@]}"; do
  pkg="$(crate_package "$name" || true)"
  if [ -n "$pkg" ]; then
    PKG_ARGS+=(-p "$pkg")
  fi
done

# --- actions ----------------------------------------------------------------
if [ "$DRY_RUN" -eq 1 ]; then
  warn "dry-run mode: nothing will be built, installed or restarted"
fi

plugins_note=""
if [ "${#PLUGIN_NAMES[@]}" -gt 0 ]; then
  plugins_note=" $(dim "+ plugins: ${PLUGIN_NAMES[*]}")"
fi
info "Building: neoscope, neoscope-gui${plugins_note}"
if [ "$DRY_RUN" -eq 1 ]; then
  info "would run: $(dim "cargo build --manifest-path rs/Cargo.toml --release ${PKG_ARGS[*]}")"
else
  cargo build --manifest-path rs/Cargo.toml --release "${PKG_ARGS[@]}"
  success "build complete"
fi

info "Stopping running neoscope GUI/daemon"
HAS_SYSTEMD_UNIT=0
if command -v systemctl >/dev/null 2>&1 && systemctl --user cat neoscope.service >/dev/null 2>&1; then
  HAS_SYSTEMD_UNIT=1
fi
if [ "$DRY_RUN" -eq 1 ]; then
  info "would stop: neoscope-gui and neoscope daemon $(dim "(systemd unit: $([ "$HAS_SYSTEMD_UNIT" -eq 1 ] && echo yes || echo no))")"
else
  # Stop GUI first so it doesn't fight over visibility/focus.
  pkill -x neoscope-gui >/dev/null 2>&1 || true
  if [ "$HAS_SYSTEMD_UNIT" -eq 1 ]; then
    systemctl --user stop neoscope.service >/dev/null 2>&1 || true
  fi
  pkill -x neoscope >/dev/null 2>&1 || true
  # Give the old process a moment to release socket/files.
  sleep 0.2
  success "stopped running processes"
fi

info "Installing binaries, UI and assets to $(dim "$SHARE_DIR")"
if [ "$DRY_RUN" -eq 1 ]; then
  info "would install: neoscope, neoscope-gui $(dim "-> $LIB_DIR")"
  info "would copy: assets/ui $(dim "-> $UI_DIR"), assets/colorschemes $(dim "-> $COLORSCHEMES_DIR")"
  info "would copy: assets/config.json $(dim "-> $SHARE_DIR/config.json")"
else
  install -d "$LIB_DIR" "$UI_DIR" "$COLORSCHEMES_DIR" "$BUILTIN_DIR"
  install -m 0755 rs/target/release/neoscope "$LIB_DIR/neoscope"
  install -m 0755 rs/target/release/neoscope-gui "$LIB_DIR/neoscope-gui"
  cp -R assets/ui/. "$UI_DIR/"
  cp -R assets/colorschemes/. "$COLORSCHEMES_DIR/"
  install -m 0644 assets/config.json "$SHARE_DIR/config.json"
  success "installed core"
fi

install_plugin() { # $1 = id, $2 = source dir, $3 = target base dir
  local name="$1"
  local src_dir="$2"
  local target_base="$3"
  local target="$target_base/$name"
  local manifest="$src_dir/plugin.json"
  local exec_name
  exec_name="$(sed -n 's/.*"exec"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -n 1)"

  if [ "$DRY_RUN" -eq 1 ]; then
    if [ -n "$exec_name" ]; then
      info "would install plugin $name: $(dim "built binary rs/target/release/$exec_name + assets -> $target")"
    else
      info "would install plugin $name: $(dim "assets -> $target")"
    fi
    return 0
  fi

  install -d "$target"
  if [ -n "$exec_name" ]; then
    local bin="rs/target/release/$exec_name"
    if [ ! -f "$bin" ]; then
      error "built binary not found: $bin"
      exit 1
    fi
    install -m 0755 "$bin" "$target/$exec_name"
  fi
  # Sync the rest of the plugin folder (manifest, icons, QML slots, docs)
  # so checkhealth asset checks and UI slots keep working after updates.
  for asset in "$src_dir"/*; do
    [ -f "$asset" ] || continue
    base="$(basename -- "$asset")"
    [ "$base" = "$exec_name" ] && continue
    install -m 0644 "$asset" "$target/$base"
  done
  success "installed $(basename -- "$target_base") plugin: $name"
}

for name in "${BUILTIN_NAMES[@]}"; do
  install_plugin "$name" "builtin/$name" "$BUILTIN_DIR"
done

if [ "${#EXTRAS_NAMES[@]}" -gt 0 ]; then
  for name in "${EXTRAS_NAMES[@]}"; do
    install_plugin "$name" "extras/$name" "$EXTRAS_DIR"
  done
else
  info "no extras requested $(dim "(use --extras=all or --extras=name1,name2 to install some)")"
fi

if [ "$HAS_SYSTEMD_UNIT" -eq 1 ]; then
  if [ "$DRY_RUN" -eq 1 ]; then
    info "would refresh systemd user unit"
  else
    SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
    install -d "$SYSTEMD_USER_DIR"
    sed "s|^ExecStart=.*|ExecStart=$PREFIX/bin/neoscope daemon start|" \
      assets/systemd/user/neoscope.service \
      > "$SYSTEMD_USER_DIR/neoscope.service"
    chmod 0644 "$SYSTEMD_USER_DIR/neoscope.service"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    success "refreshed systemd user unit"
  fi
fi

info "Starting neoscope daemon"
if [ "$DRY_RUN" -eq 1 ]; then
  if [ "$HAS_SYSTEMD_UNIT" -eq 1 ]; then
    info "would run: $(dim "systemctl --user start neoscope.service")"
  else
    info "would start: $(dim "$LIB_DIR/neoscope daemon start")"
  fi
  success "dry-run finished (nothing changed)"
  exit 0
fi

if [ "$HAS_SYSTEMD_UNIT" -eq 1 ]; then
  systemctl --user start neoscope.service
else
  nohup "$LIB_DIR/neoscope" daemon start >"$DAEMON_LOG" 2>&1 &
  disown || true
fi

up=0
for _ in $(seq 1 30); do
  if "$LIB_DIR/neoscope" daemon status >/dev/null 2>&1; then
    up=1
    break
  fi
  sleep 0.1
done

if [ "$up" -eq 1 ]; then
  success "daemon is up"
else
  warn "daemon did not respond yet"
  printf '  %s\n' "$(dim "Check: systemctl --user status neoscope.service --no-pager")" >&2
  printf '  %s\n' "$(dim "Log:   $DAEMON_LOG")" >&2
fi

success "done — builtin: ${BUILTIN_NAMES[*]}${EXTRAS_NAMES:+ | extras: ${EXTRAS_NAMES[*]}}"
info "test with: $(dim "neoscope gui toggle")"
