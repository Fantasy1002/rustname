#!/usr/bin/env sh
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
APP="$ROOT/rustname.app"
BIN="$ROOT/target/release/rustname"

if [ ! -d "$APP" ]; then
  echo "Create rustname.app with cargo-bundle or package the release binary first." >&2
  exit 1
fi

if [ "${1:-}" = "--autostart" ]; then
  osascript -e "tell application \"System Events\" to make login item at end with properties {path:\"$APP\", hidden:true}"
fi
