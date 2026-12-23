#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")"
cargo build --release --target-dir target

app="target/release/Slate.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/slate "$app/Contents/MacOS/slate"
cp assets/Slate.icns "$app/Contents/Resources/Slate.icns"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Slate</string>
  <key>CFBundleDisplayName</key><string>Slate</string>
  <key>CFBundleIdentifier</key><string>com.local.slate</string>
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
diskutil image create from --volumeName Slate --format UDZO "$app" target/release/Slate.dmg

echo "Created $app and target/release/Slate.dmg"
echo "Drag Slate.app to Applications, then keep it in the Dock."
