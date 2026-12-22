#!/usr/bin/env bash
# Check the Studio Display setup. No root needed; changes nothing unless --dim.
#   ./tools/verify.sh        checks only
#   ./tools/verify.sh --dim  also dims the display for a second to prove control
set -uo pipefail
HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
APP_ID=com.eddownes.StudioDisplayApplet
BIN=$HOME/.local/bin
CFG=$HERE/../lib/cosmic_config.py
pass=0; fail=0
ok()  { printf '  \033[32mPASS\033[0m %s\n' "$*"; pass=$((pass+1)); }
bad() { printf '  \033[31mFAIL\033[0m %s\n' "$*"; fail=$((fail+1)); }
inf() { printf '  ---- %s\n' "$*"; }
check() { local text=$1 hint=$2; shift 2; if "$@" >/dev/null 2>&1; then ok "$text"; else bad "$text ($hint)"; fi; }

echo "Installed"
check "permission rule" "run ./install.sh --only brightness" cmp -s "$HERE/../files/70-studio-display.rules" /etc/udev/rules.d/70-studio-display.rules
check "studio-brightness" "run ./install.sh --only brightness" test -x "$BIN/studio-brightness"
check "brightness keys point at studio-brightness-key" "run ./install.sh --only keys" python3 -I "$CFG" keys-check
check "studio-brightness-key" "run ./install.sh --only keys" test -x "$BIN/studio-brightness-key"
check "Monitor Controls applet" "run ./install.sh --only applet" test -x "$BIN/studio-display-applet"
check "applet is in the top bar" "add it in Settings > Desktop > Panel > Applets" python3 -I "$CFG" panel-check "$APP_ID"
check "applet is running" "log out and back in" pgrep -f "^$BIN/studio-display-applet\$"

echo "Display"
model=
for d in /sys/bus/usb/devices/*; do
  [[ "$(cat "$d/idVendor" 2>/dev/null)" == 05ac ]] || continue
  case "$(cat "$d/idProduct")" in 1114) model="2022 model" ;; 1118) model="2026 model" ;; esac
done
if [[ -z "$model" ]]; then
  inf "no Studio Display connected; connect it and run this again"
else
  ok "Studio Display connected ($model)"
  status=$("$BIN/studio-display-applet" --check 2>&1)
  if grep -q '^studio-mode 5120x2880' <<<"$status"; then ok "running at 5120x2880"
  else bad "not running at 5120x2880: $(grep '^studio-mode' <<<"$status" || echo "$status")"; fi
  if grep -q '^phantom none' <<<"$status"; then ok "phantom second monitor is off"
  else bad "phantom second monitor is on (run: studio-display-applet --fix-phantom)"; fi
  if now=$("$BIN/studio-brightness" get 2>&1); then ok "brightness readable (${now}%)"
  else bad "brightness: $now"; fi
  if [[ "${1:-}" == --dim && "$now" =~ ^[0-9]+$ ]]; then
    to=$(( now >= 50 ? now - 30 : now + 30 ))
    "$BIN/studio-brightness" set "$to" >/dev/null; sleep 1
    got=$("$BIN/studio-brightness" get); "$BIN/studio-brightness" set "$now" >/dev/null
    if [[ "$got" == "$to" ]]; then ok "brightness changed to $to% and back"; else bad "asked for $to%, got $got%"; fi
  fi
  nodes=$(wpctl status 2>/dev/null)
  section() { sed -n "/^$1/,/^[A-Z]/p" <<<"$nodes"; }
  audio=$(section Audio); video=$(section Video)
  if sed -n '/Sinks:/,/Sources:/p' <<<"$audio" | grep -q 'Studio Display'; then ok "speakers"; else bad "speakers not found"; fi
  if sed -n '/Sources:/,/Filters:/p' <<<"$audio" | grep -q 'Studio Display'; then ok "microphone"; else bad "microphone not found"; fi
  if sed -n '/Sources:/,/Filters:/p' <<<"$video" | grep -q 'Studio Display'; then ok "webcam"; else bad "webcam not found"; fi
fi
printf '\n%d passed, %d failed\n' "$pass" "$fail"
[[ $fail -eq 0 ]]
