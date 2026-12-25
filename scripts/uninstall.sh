#!/usr/bin/env bash
set -euo pipefail

LABEL="org.macdewin.app"
PLIST="$HOME/Library/LaunchAgents/${LABEL}.plist"
APP_DEST="/Applications/MacDeWin.app"
LOG="$HOME/Library/Logs/MacDeWin.log"

echo "=== MacDeWin Uninstaller ==="

launchctl bootout "gui/$(id -u)/${LABEL}" 2>/dev/null || true
pkill -f "/Applications/MacDeWin.app/Contents/MacOS/MacDeWin" 2>/dev/null || true

rm -f "$PLIST" "$LOG" /tmp/macdewin.lock
rm -rf "$APP_DEST"

# Reset kernel HID UserKeyMapping on keyboards
hidutil property --matching '{"UsagePage":1,"Usage":6}' --set '{"UserKeyMapping":[]}' >/dev/null 2>&1 || true

echo "MacDeWin has been cleanly uninstalled."
echo "Note: If you want to revert Japanese IME Windows mode, run:"
echo "  defaults write com.apple.inputmethod.Kotoeri JIMPrefWindowsModeKey -bool false"
