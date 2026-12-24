#!/bin/sh
# Arma la app en dist/. El archivo se sigue llamando "Jeep Diag.app" para que las ya instaladas se puedan actualizar.
# Firma local: sirve en este Mac, no para repartirla.
set -eu
cd "$(dirname "$0")"
# Con PROGRAMA se empaqueta uno ya compilado.
programa="${PROGRAMA:-}"
if [ -z "$programa" ]; then
  cargo build --release
  programa=target/release/jeep-diag
fi
app="dist/Jeep Diag.app"
iconos="$(mktemp -d)/jeep.iconset"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$iconos"
cp "$programa" "$app/Contents/MacOS/jeep-diag"
for lado in 16 32 128 256 512; do
  sips -z $lado $lado recursos/icono.png --out "$iconos/icon_${lado}x${lado}.png" >/dev/null
  doble=$((lado * 2))
  sips -z $doble $doble recursos/icono.png --out "$iconos/icon_${lado}x${lado}@2x.png" >/dev/null
done
iconutil -c icns "$iconos" -o "$app/Contents/Resources/jeep.icns"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>openOBD</string>
  <key>CFBundleDisplayName</key><string>openOBD</string>
  <key>CFBundleIdentifier</key><string>local.jeep-diag</string>
  <key>CFBundleExecutable</key><string>jeep-diag</string>
  <key>CFBundleIconFile</key><string>jeep</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleDevelopmentRegion</key><string>es</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Lista: $PWD/$app"
