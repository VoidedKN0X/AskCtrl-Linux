#!/bin/sh
# Build AskCtrl for the phone here, then install it into the phone user's ~/.local
# (no root needed): binary, app-grid entry and icon. A running AskCtrl keeps going on the old
# binary until it's closed (or, with the background check on, until the next login).
#   PHONE=user@172.16.42.1 scripts/install-phone.sh      (PROFILE=phonetest for a quicker build)
set -eu
cd "$(dirname "$0")/.."
PHONE="${PHONE:-user@172.16.42.1}"
SSH_OPTS="${SSH_OPTS:-}"
PROFILE="${PROFILE:-release}"
sh scripts/build-phone.sh --profile "$PROFILE"
tar -cf - -C "target/aarch64-unknown-linux-musl/$PROFILE" askctrl -C "$PWD/data" com.vknxworks.AskCtrl.desktop -C "$PWD/data/icons" com.vknxworks.AskCtrl.png |
ssh $SSH_OPTS "$PHONE" 'set -e
  d=$(mktemp -d); tar -xf - -C "$d"
  mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
  install -m 755 "$d/askctrl" ~/.local/bin/askctrl
  sed "s#^Exec=askctrl#Exec=$HOME/.local/bin/askctrl#" "$d/com.vknxworks.AskCtrl.desktop" > ~/.local/share/applications/com.vknxworks.AskCtrl.desktop
  install -m 644 "$d/com.vknxworks.AskCtrl.png" ~/.local/share/icons/hicolor/256x256/apps/
  rm -rf "$d"
  gtk4-update-icon-cache -q -t -f ~/.local/share/icons/hicolor 2>/dev/null || true
  update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
  echo "installed: ~/.local/bin/askctrl"'
