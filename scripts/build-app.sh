#!/usr/bin/env bash
set -euo pipefail

# Build MacDeWin.app (clean, reproducible, stripped of local paths)
# Usage:
#   ./scripts/build-app.sh              # Native architecture build
#   UNIVERSAL=1 ./scripts/build-app.sh  # Universal binary (arm64 + x86_64)

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/MacDeWin.app"
VERSION="$(grep '^version' "$ROOT_DIR/Cargo.toml" | head -1 | sed -E 's/.*"([^"]+)".*/\1/')"

cd "$ROOT_DIR"

# Strip local machine path prefixes from panic/debug metadata for privacy & reproducibility
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${ROOT_DIR}=. --remap-path-prefix=${HOME}=~"

mkdir -p "$DIST_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

if [[ -f "$ROOT_DIR/assets/AppIcon.icns" ]]; then
    cp "$ROOT_DIR/assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

if [[ "${UNIVERSAL:-0}" == "1" ]]; then
    echo "Building Universal Binary (arm64 + x86_64)..."
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    lipo -create \
        "$ROOT_DIR/target/aarch64-apple-darwin/release/macdewin" \
        "$ROOT_DIR/target/x86_64-apple-darwin/release/macdewin" \
        -output "$APP_DIR/Contents/MacOS/MacDeWin"
else
    echo "Building native release binary..."
    cargo build --release
    cp "$ROOT_DIR/target/release/macdewin" "$APP_DIR/Contents/MacOS/MacDeWin"
fi

chmod 755 "$APP_DIR/Contents/MacOS/MacDeWin"

cat > "$APP_DIR/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>ja</string>
    <key>CFBundleExecutable</key>
    <string>MacDeWin</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>org.macdewin.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>MacDeWin</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

# Ad-hoc sign by default (no personal certificate/email embedded).
# Override with SIGN_IDENTITY="Developer ID Application: ..." for notarized releases.
SIGN_ID="${SIGN_IDENTITY:--}"
codesign --force --deep --sign "$SIGN_ID" "$APP_DIR"
codesign --verify --verbose=2 "$APP_DIR"

echo "Built: $APP_DIR (v${VERSION})"
ls -lh "$APP_DIR/Contents/MacOS/MacDeWin"
