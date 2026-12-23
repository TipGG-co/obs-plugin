#!/bin/sh
# Builds the macOS plugin into target/tipgg.plugin.
#   --install     also puts it into this user's OBS plugins
#   --installers  makes target/TipGG-OBS-macOS.pkg (Apple silicon and Intel) and target/TipGG-OBS-Windows.exe;
#                 needs `brew install mingw-w64 makensis` and `rustup target add` for the three targets below
set -eu
cd "$(dirname "$0")"
mode=${1:-}
targets=$(rustc -vV | sed -n 's/^host: //p')
if [ "$mode" = --installers ]; then targets="aarch64-apple-darwin x86_64-apple-darwin"; fi
bundle=target/tipgg.plugin
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"

# Panic messages hold source paths; this keeps the builder's home folder, and so their name, out of them.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"
set --
for target in $targets; do
  cargo build --release --locked --target "$target"
  set -- "$@" "target/$target/release/libtipgg.dylib"
done
lipo -create "$@" -output "$bundle/Contents/MacOS/tipgg"
install_name_tool -id @rpath/tipgg "$bundle/Contents/MacOS/tipgg" 2>/dev/null # the default is a path in the home folder
python3 packaging/third-party-notices.py
cp LICENSE target/THIRD-PARTY-NOTICES.txt "$bundle/Contents/Resources/"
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
# Ad-hoc: macOS warns about the installer until it has a Developer ID signature and notarization.
codesign --force --sign - "$bundle"
echo "Built $bundle"

plugins="Library/Application Support/obs-studio/plugins"
case "$mode" in
--install)
  mkdir -p "$HOME/$plugins"
  rm -rf "$HOME/$plugins/tipgg.plugin"
  cp -R "$bundle" "$HOME/$plugins/"
  echo "Installed. Restart OBS; the panel is under Docks > TipGG."
  ;;
--installers)
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  mkdir -p "$work/root/$plugins"
  cp -R "$bundle" "$work/root/$plugins/"
  pkgbuild --analyze --root "$work/root" "$work/component.plist" >/dev/null
  # Otherwise macOS updates any other copy of the plugin it knows of, such as target/tipgg.plugin, and not OBS's.
  plutil -replace 0.BundleIsRelocatable -bool NO "$work/component.plist"
  plutil -replace 0.BundleIsVersionChecked -bool NO "$work/component.plist"
  pkgbuild --root "$work/root" --component-plist "$work/component.plist" \
    --identifier co.tipgg.obs-plugin --version "$version" "$work/plugin.pkg" >/dev/null
  productbuild --distribution packaging/macos/Distribution.xml --resources packaging/macos/Resources \
    --package-path "$work" target/TipGG-OBS-macOS.pkg >/dev/null
  cargo build --release --locked --target x86_64-pc-windows-gnu
  makensis -V2 "-DVERSION=$version" packaging/windows.nsi
  echo "Built target/TipGG-OBS-macOS.pkg and target/TipGG-OBS-Windows.exe"
  ;;
esac
