#!/usr/bin/env bash
# Build the Rust edition's AppImage from its release binary (one file to
# download, run and pin, with the dictz icon and a menu entry — like the
# Python edition's AppImage).
#
# Usage:  bash packaging/appimage/build_appimage_rs.sh BINARY OUTPUT.AppImage
#   e.g.  bash packaging/appimage/build_appimage_rs.sh dictz-rs/target/release/dictz dictz-rs-linux-x86_64.AppImage
set -euo pipefail

cd "$(dirname "$0")/../.."

BIN="$1"
OUT="$2"
ARCH="${ARCH:-$(uname -m)}"
APPDIR="build/dictz-rs.AppDir"
TOOLS="build/appimage-tools"
APPIMAGETOOL="$TOOLS/appimagetool"
export APPIMAGE_EXTRACT_AND_RUN=1   # appimagetool runs without FUSE

mkdir -p "$TOOLS"
if [ ! -x "$APPIMAGETOOL" ]; then
    echo "==> Downloading appimagetool"
    curl -fsSL -o "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
    chmod +x "$APPIMAGETOOL"
fi

echo "==> Laying out $APPDIR"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
cp "$BIN" "$APPDIR/usr/bin/dictz"
chmod +x "$APPDIR/usr/bin/dictz"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/dictz" "$@"
EOF
chmod +x "$APPDIR/AppRun"

cat > "$APPDIR/dictz.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=dictz
GenericName=Offline Dictionary
Comment=Multi-format offline dictionary (GoldenDict-style), Rust edition
Exec=dictz
Icon=dictz
Categories=Office;Dictionary;Education;
Terminal=false
EOF

# the dictz icon (packaging/icons, rendered by make_icons.py)
cp packaging/icons/dictz-256.png "$APPDIR/dictz.png"
cp "$APPDIR/dictz.png" "$APPDIR/.DirIcon"

echo "==> Packing $OUT"
ARCH="$ARCH" "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT"
ls -lh "$OUT"
