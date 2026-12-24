#!/bin/sh
# Builds dist/openOBD.app. The signature is local ("ad hoc"): the app is not notarised by Apple.
set -eu
cd "$(dirname "$0")/.."
# Set PROGRAM to package one that is already built.
program="${PROGRAM:-}"
if [ -z "$program" ]; then
  cargo build --release
  program="${CARGO_TARGET_DIR:-target}/release/openobd"
fi
app="${APP:-dist/openOBD.app}"
icons="$(mktemp -d)/openobd.iconset"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
cp "$program" "$app/Contents/MacOS/openobd"
# Copies installed as Jeep Diag (up to 0.16.0) only accept an update that has a program with this name.
ln -s openobd "$app/Contents/MacOS/jeep-diag"
for side in 16 32 128 256 512; do
  sips -z $side $side assets/icon.png --out "$icons/icon_${side}x${side}.png" >/dev/null
  double=$((side * 2))
  sips -z $double $double assets/icon.png --out "$icons/icon_${side}x${side}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/openobd.icns"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>openOBD</string>
  <key>CFBundleDisplayName</key><string>openOBD</string>
  <key>CFBundleIdentifier</key><string>io.github.ifritisz.openobd</string>
  <key>CFBundleExecutable</key><string>openobd</string>
  <key>CFBundleIconFile</key><string>openobd</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleDevelopmentRegion</key><string>es</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Ready: $app"
