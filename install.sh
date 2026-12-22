#!/usr/bin/env bash
# popos2604-studio-display — brightness, keys and a top-bar menu for the Apple
# Studio Display on Pop!_OS 26.04 COSMIC. See README.md.
#
# Run as your normal user; sudo is used only where needed. Safe to run again.
#
#   ./install.sh                     install everything
#   ./install.sh --only brightness   just one component (repeatable):
#                                    brightness | keys | applet
#   ./install.sh --no-panel          don't add the applet to the top bar
#   ./install.sh --no-restart        don't restart an applet that is running
#   ./install.sh --keep-build        keep the 1.4 GB of applet build files
set -Eeuo pipefail

REPO_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
TAG=popos2604-studio-display
APP_ID=com.eddownes.StudioDisplayApplet
BIN=$HOME/.local/bin
APPS=$HOME/.local/share/applications
RULE=70-studio-display.rules
BUILD_PKGS=(cargo rustc gcc pkg-config libxkbcommon-dev libwayland-dev)

log()  { printf '\033[1;32m[%s]\033[0m %s\n' "$TAG" "$*"; }
warn() { printf '\033[1;33m[%s] warning:\033[0m %s\n' "$TAG" "$*" >&2; }
die()  { printf '\033[1;31m[%s] error:\033[0m %s\n' "$TAG" "$*" >&2; exit 1; }
trap 'die "stopped at line $LINENO: $BASH_COMMAND"' ERR

COMPONENTS=()
PANEL=1 RESTART=1 KEEP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --only) COMPONENTS+=("${2:?--only needs a component}"); shift 2 ;;
    --no-panel) PANEL=0; shift ;;
    --no-restart) RESTART=0; shift ;;
    --keep-build) KEEP_BUILD=1; shift ;;
    -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
    *) die "unknown option: $1 (see --help)" ;;
  esac
done
[[ ${#COMPONENTS[@]} -eq 0 ]] && COMPONENTS=(brightness keys applet)
for c in "${COMPONENTS[@]}"; do
  case "$c" in brightness|keys|applet) ;; *) die "unknown component: $c" ;; esac
done
want() { local c; for c in "${COMPONENTS[@]}"; do [[ "$c" == "$1" ]] && return 0; done; return 1; }

# ---------------------------------------------------------------- preflight
[[ $EUID -ne 0 ]] || die "run as your normal user, not root (sudo is used where needed)"
. /etc/os-release
[[ "${ID:-}" == pop && "${VERSION_ID:-}" == 26.04 ]] ||
  warn "tested on Pop!_OS 26.04 only; this is ${PRETTY_NAME:-unknown}"
command -v cosmic-randr >/dev/null || die "cosmic-randr not found: this needs the COSMIC desktop"
command -v python3 >/dev/null || die "python3 not found"

# Replace a file even if an older setup left a link there.
put() { mkdir -p "$(dirname "$2")"; rm -f "$2"; install -m "${3:-755}" "$1" "$2"; }

# ---------------------------------------------------------------- brightness
if want brightness; then
  log "[brightness] installing studio-brightness"
  put "$REPO_DIR/files/studio-brightness" "$BIN/studio-brightness"
  if cmp -s "$REPO_DIR/files/$RULE" "/etc/udev/rules.d/$RULE"; then
    log "[brightness] permission rule already in place"
  else
    log "[brightness] installing the permission rule (needs sudo)"
    sudo install -m 644 "$REPO_DIR/files/$RULE" "/etc/udev/rules.d/$RULE"
    sudo udevadm control --reload
    sudo udevadm trigger --action=add --subsystem-match=hidraw
    sudo udevadm settle --timeout=10 || true
  fi
fi

# ---------------------------------------------------------------- keys
if want keys; then
  [[ -x "$BIN/studio-brightness" ]] || die "[keys] needs the brightness component: ./install.sh --only brightness --only keys"
  log "[keys] pointing COSMIC's brightness keys at studio-brightness-key"
  put "$REPO_DIR/files/studio-brightness-key" "$BIN/studio-brightness-key"
  python3 -I "$REPO_DIR/lib/cosmic_config.py" keys-set "$BIN/studio-brightness-key"
fi

# ---------------------------------------------------------------- applet
if want applet; then
  missing=()
  for p in "${BUILD_PKGS[@]}"; do
    [[ "$(dpkg-query -W -f='${db:Status-Status}' "$p" 2>/dev/null)" == installed ]] || missing+=("$p")
  done
  if [[ ${#missing[@]} -gt 0 ]]; then
    log "[applet] installing build tools: ${missing[*]} (needs sudo)"
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends "${missing[@]}"
  fi
  log "[applet] building (about 2 minutes on a fast laptop, longer on others)"
  target=${CARGO_TARGET_DIR:-$REPO_DIR/applet/target}
  (cd "$REPO_DIR/applet" && cargo build --release --locked --target-dir "$target")
  put "$target/release/studio-display-applet" "$BIN/studio-display-applet"
  mkdir -p "$APPS"
  sed "s|^Exec=.*|Exec=$BIN/studio-display-applet|" \
    "$REPO_DIR/applet/data/$APP_ID.desktop" > "$APPS/$APP_ID.desktop"
  if [[ $KEEP_BUILD -eq 0 && -z "${CARGO_TARGET_DIR:-}" ]]; then
    rm -rf "$REPO_DIR/applet/target"
  fi

  if [[ $PANEL -eq 1 ]]; then
    if python3 -I "$REPO_DIR/lib/cosmic_config.py" panel-add "$APP_ID"; then
      log "[applet] in the top bar (its icon shows only while a Studio Display is connected)"
    else
      warn "couldn't edit the top bar; add 'Monitor Controls' in Settings > Desktop > Panel > Applets"
    fi
  fi
  if [[ $RESTART -eq 1 ]] && pkill -f "^$BIN/studio-display-applet\$"; then
    log "[applet] restarted the running applet"
  fi
  # COSMIC shows the display's two halves as two monitors; keep only the real one.
  "$BIN/studio-display-applet" --fix-phantom || warn "couldn't check for the phantom second monitor"
fi

log "Done. Check it with: ./tools/verify.sh"
