#!/usr/bin/env sh
set -eu

rm -f "$HOME/.config/autostart/rustname.desktop"
rm -f "$HOME/.local/share/nemo/actions/rustname.nemo_action"
rm -f "$HOME/.local/share/kio/servicemenus/rustname.desktop"
rm -f "$HOME/.local/share/nautilus/scripts/Mit rustname umbenennen"

THUNAR="$HOME/.config/Thunar/uca.xml"
if [ -f "$THUNAR" ]; then
  sed -i '/rustname-thunar-action:start/,/rustname-thunar-action:end/d' "$THUNAR"
fi
