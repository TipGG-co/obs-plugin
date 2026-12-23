#!/bin/sh
# Builds the macOS plugin into target/tipgg.plugin; with --install, also into this user's OBS plugins.
set -eu
cd "$(dirname "$0")"
cargo build --release
bundle=target/tipgg.plugin
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp target/release/libtipgg.dylib "$bundle/Contents/MacOS/tipgg"
cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>tipgg</string>
  <key>CFBundleIdentifier</key><string>co.tipgg.obs-plugin</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>TipGG</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
</dict>
</plist>
PLIST
# Signed for this computer only; a release needs a Developer ID signature and notarization.
codesign --force --sign - "$bundle"
echo "Built $bundle"
if [ "${1:-}" = --install ]; then
  plugins="$HOME/Library/Application Support/obs-studio/plugins"
  mkdir -p "$plugins"
  rm -rf "$plugins/tipgg.plugin"
  cp -R "$bundle" "$plugins/"
  echo "Installed. Restart OBS; the panel is under Docks > TipGG."
fi
