#!/usr/bin/env bash
set -euo pipefail

REPO="keita321/MacDeWin"
APP_DEST="/Applications/MacDeWin.app"
LABEL="org.macdewin.app"
PLIST="$HOME/Library/LaunchAgents/${LABEL}.plist"
LOG="$HOME/Library/Logs/MacDeWin.log"

echo "=== MacDeWin Installer ==="

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

# Download latest universal release zip from GitHub Releases
ZIP_URL="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
  | grep -oE '"browser_download_url":\s*"[^"]*macos-universal\.zip"' \
  | head -1 | sed -E 's/.*"([^"]+)"/\1/')"

if [[ -z "$ZIP_URL" ]]; then
    echo "Error: Could not find a macOS release artifact on GitHub Releases."
    echo "You can build from source instead: git clone https://github.com/${REPO}.git && cd MacDeWin && ./scripts/build-app.sh"
    exit 1
fi

echo "Downloading: $ZIP_URL"
curl -fL "$ZIP_URL" -o "$TMP_DIR/MacDeWin.zip"
ditto -xk "$TMP_DIR/MacDeWin.zip" "$TMP_DIR/extracted"

# Stop existing LaunchAgent if running
launchctl bootout "gui/$(id -u)/${LABEL}" 2>/dev/null || true
pkill -f "/Applications/MacDeWin.app/Contents/MacOS/MacDeWin" 2>/dev/null || true

# Install .app and clear quarantine flag
rm -rf "$APP_DEST"
cp -R "$TMP_DIR/extracted/MacDeWin.app" "$APP_DEST"
xattr -dr com.apple.quarantine "$APP_DEST" 2>/dev/null || true

# Enable macOS native Japanese IME Windows-style key mode
defaults write com.apple.inputmethod.Kotoeri JIMPrefWindowsModeKey -bool true
killall JapaneseIM-RomajiTyping 2>/dev/null || true

# Configure LaunchAgent for login auto-start
mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
cat > "$PLIST" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>${LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>/Applications/MacDeWin.app/Contents/MacOS/MacDeWin</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ThrottleInterval</key>
    <integer>2</integer>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>StandardErrorPath</key>
    <string>${LOG}</string>
</dict>
</plist>
EOF

launchctl bootstrap "gui/$(id -u)" "$PLIST"

echo ""
echo "Installed MacDeWin to ${APP_DEST}!"
echo ""
echo "Final step: Enable MacDeWin in:"
echo "  System Settings -> Privacy & Security -> Accessibility"
echo ""
open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility" || true
open -R "$APP_DEST" || true
