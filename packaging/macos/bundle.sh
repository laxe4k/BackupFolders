#!/usr/bin/env bash
# Construit « Backup Folders.app » à partir du binaire, puis :
#   - backupfolders-<plateforme>.pkg : installeur (installe dans /Applications)
#   - backupfolders-<plateforme>.dmg : portable, glisser-déposer (utilisé aussi par la mise à jour auto)
# Usage : packaging/macos/bundle.sh <binaire> <version> <plateforme> <dossier-sortie>
set -euo pipefail
BIN="$1"; VERSION="$2"; PLATFORM="$3"; OUT="$4"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORK="$(mktemp -d)"
STAGE="$WORK/root"
APP="$STAGE/Backup Folders.app"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT"
cp "$BIN" "$APP/Contents/MacOS/backupfolders"
chmod 755 "$APP/Contents/MacOS/backupfolders"
sed "s/__VERSION__/$VERSION/g" "$ROOT/packaging/macos/Info.plist" > "$APP/Contents/Info.plist"

# Icône .icns depuis le PNG
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$ROOT/assets/logo.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$ROOT/assets/logo.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# Signature ad hoc (obligatoire pour lancer un binaire arm64)
codesign --force --deep --sign - "$APP"

# Installable : .pkg vers /Applications (bundle non « relocatable » : toujours dans /Applications)
pkgbuild --analyze --root "$STAGE" "$WORK/component.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$WORK/component.plist"
pkgbuild --root "$STAGE" --component-plist "$WORK/component.plist" \
  --identifier com.laxe4k.backupfolders --version "$VERSION" \
  --install-location /Applications \
  "$OUT/backupfolders-$PLATFORM.pkg"

# Portable : .dmg avec raccourci vers /Applications
DMG_SRC="$WORK/dmg"
mkdir -p "$DMG_SRC"
cp -R "$APP" "$DMG_SRC/"
ln -s /Applications "$DMG_SRC/Applications"
hdiutil create -volname "Backup Folders" -srcfolder "$DMG_SRC" -ov -format UDZO \
  "$OUT/backupfolders-$PLATFORM.dmg"

rm -rf "$WORK"
