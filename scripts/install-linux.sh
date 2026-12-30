#!/usr/bin/env sh
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
BIN="$ROOT/target/release/rustname"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.config/autostart"

ln -sf "$BIN" "$HOME/.local/bin/rustname"

cat > "$HOME/.local/share/applications/rustname.desktop" <<EOF
[Desktop Entry]
Name=rustname
Exec=$BIN
Type=Application
Terminal=false
Categories=Utility;
EOF

case "${1:-}" in
  --autostart)
    cp "$HOME/.local/share/applications/rustname.desktop" "$HOME/.config/autostart/rustname.desktop"
    ;;
esac
