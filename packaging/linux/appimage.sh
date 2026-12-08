#!/usr/bin/env bash
# Construit backupfolders-<plateforme>.AppImage (version portable Linux, un seul fichier exécutable).
# Usage : packaging/linux/appimage.sh <binaire> <plateforme> <dossier-sortie>
set -euo pipefail
BIN="$1"; PLATFORM="$2"; OUT="$3"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORK="$(mktemp -d)"
APPDIR="$WORK/BackupFolders.AppDir"
case "$(uname -m)" in
  x86_64) ARCH=x86_64 ;;
  aarch64|arm64) ARCH=aarch64 ;;
  *) echo "Architecture non gérée : $(uname -m)" >&2; exit 1 ;;
esac

mkdir -p "$APPDIR/usr/bin" "$OUT"
install -m 755 "$BIN" "$APPDIR/usr/bin/backupfolders"
cp "$ROOT/packaging/linux/backupfolders.desktop" "$APPDIR/backupfolders.desktop"
cp "$ROOT/assets/logo.png" "$APPDIR/backupfolders.png"
ln -s backupfolders.png "$APPDIR/.DirIcon"
cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/backupfolders" "$@"
RUN
chmod 755 "$APPDIR/AppRun"

TOOL="$WORK/appimagetool"
curl -fsSL -o "$TOOL" \
  "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
chmod +x "$TOOL"
# Pas de FUSE sur les runners CI : l'outil s'extrait et s'exécute.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" "$TOOL" --no-appstream "$APPDIR" \
  "$OUT/backupfolders-$PLATFORM.AppImage"

rm -rf "$WORK"
