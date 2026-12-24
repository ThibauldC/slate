#!/bin/bash
# Builds "build/Slate Blood.app" and build/SlateBlood.dmg.
set -euo pipefail

cd "$(dirname "$0")"
mkdir -p build
blood build -o build/slate

app="build/Slate Blood.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/fonts"
cp build/slate "$app/Contents/MacOS/slate"
cp assets/Slate.icns "$app/Contents/Resources/Slate.icns"
cp assets/fonts/* "$app/Contents/Resources/fonts/"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Slate Blood</string>
  <key>CFBundleDisplayName</key><string>Slate Blood</string>
  <key>CFBundleIdentifier</key><string>com.local.slate-blood</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>slate</string>
  <key>CFBundleIconFile</key><string>Slate.icns</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
rm -f build/SlateBlood.dmg
diskutil image create from --volumeName "Slate Blood" --format UDZO "$app" build/SlateBlood.dmg

echo "Created $app and build/SlateBlood.dmg"
