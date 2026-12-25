#!/usr/bin/env bash
# The Rust edition as a Debian / Ubuntu / Mint package.
# Usage: bash packaging/deb/build_deb.sh BINARY VERSION OUTPUT.deb
set -euo pipefail
cd "$(dirname "$0")/../.."

BIN="$1"; VERSION="$2"; OUT="$3"
ARCH="$(dpkg --print-architecture)"
ROOT="build/deb"
rm -rf "$ROOT"
mkdir -p "$ROOT/DEBIAN" "$ROOT/usr/bin" "$ROOT/usr/share/applications" \
         "$ROOT/usr/share/icons/hicolor/256x256/apps" "$ROOT/usr/share/doc/dictz"
install -m 755 "$BIN" "$ROOT/usr/bin/dictz"
ln -s dictz "$ROOT/usr/bin/dct"
install -m 644 packaging/icons/dictz-256.png "$ROOT/usr/share/icons/hicolor/256x256/apps/dictz.png"
install -m 644 LICENSE "$ROOT/usr/share/doc/dictz/copyright"

cat > "$ROOT/usr/share/applications/dictz.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=dictz
GenericName=Offline Dictionary
Comment=Multi-format offline dictionary
Exec=dictz %F
Icon=dictz
Categories=Office;Dictionary;Education;
Terminal=false
EOF

cat > "$ROOT/DEBIAN/control" <<EOF
Package: dictz
Version: $VERSION
Architecture: $ARCH
Maintainer: Kotan Tech <noreply@kotan.tech>
Installed-Size: $(du -ks "$ROOT/usr" | cut -f1)
Depends: libc6, libasound2 | libasound2t64
Recommends: libgl1, libxkbcommon0, xdg-desktop-portal
Section: text
Priority: optional
Homepage: https://dictz.net
Description: offline dictionary for many formats
 StarDict, DSL, Babylon, MDict, Kiwix and more: search as you type, scan
 popup, sound, a catalog of free dictionaries, picture lessons and a full
 command line (dictz, dct).
EOF
dpkg-deb --build --root-owner-group "$ROOT" "$OUT"
dpkg-deb --info "$OUT"
