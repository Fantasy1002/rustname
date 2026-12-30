#!/usr/bin/env sh
set -eu

osascript -e 'tell application "System Events" to delete login item "rustname"' >/dev/null 2>&1 || true
rm -rf "$HOME/Library/Services/rustname.workflow"
