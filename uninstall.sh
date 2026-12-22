#!/usr/bin/env bash
# Remove everything install.sh added. Build tools installed with apt stay.
set -euo pipefail
REPO_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
APP_ID=com.eddownes.StudioDisplayApplet
BIN=$HOME/.local/bin
RULE=/etc/udev/rules.d/70-studio-display.rules
[[ $EUID -ne 0 ]] || { echo "run as your normal user, not root" >&2; exit 1; }

# Settings first, so COSMIC never points at a program that is gone.
python3 -I "$REPO_DIR/lib/cosmic_config.py" keys-remove
python3 -I "$REPO_DIR/lib/cosmic_config.py" panel-remove "$APP_ID"
sleep 1
pkill -f "^$BIN/studio-display-applet\$" || true
rm -f "$BIN/studio-display-applet" "$BIN/studio-brightness" "$BIN/studio-brightness-key" \
      "$HOME/.local/share/applications/$APP_ID.desktop" "$HOME/.config/studio-display/keys"
rmdir "$HOME/.config/studio-display" 2>/dev/null || true
if [[ -e $RULE ]]; then
  echo "Removing the permission rule (needs sudo)"
  sudo rm -f "$RULE"
  sudo udevadm control --reload
fi
echo "Removed. The phantom second monitor stays off; to turn it back on, use Settings > Displays."
