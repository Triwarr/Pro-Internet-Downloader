#!/usr/bin/env bash
# Builds the Linux release: linux/dist/ProInternetManager-<version>-linux-x86_64.tar.gz
# Needs: Rust (stable), curl, unzip, xz, ImageMagick (convert or magick).
# Set PIM_NO_TOOLS=1 to leave yt-dlp, ffmpeg and deno out (they are then taken from PATH).
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(dirname "$HERE")"
VERSION="$(grep -m1 '^version' "$ROOT/app/Cargo.toml" | cut -d'"' -f2)"
NAME="ProInternetManager-$VERSION-linux-x86_64"
DIST="$HERE/dist"
OUT="$DIST/$NAME"

(cd "$ROOT/app" && cargo build --release)

rm -rf "$OUT"
mkdir -p "$OUT/icons" "$DIST/tools"
install -m 755 "$ROOT/app/target/release/rust-download-manager" "$OUT/pro-internet-manager"
strip "$OUT/pro-internet-manager" || true
cp "$HERE"/install.sh "$HERE"/uninstall.sh "$HERE"/README.txt "$HERE"/*-NOTICE.txt "$OUT/"
cp "$ROOT/app/patchnotes.txt" "$OUT/"
cp "$ROOT/LICENSE" "$OUT/LICENSE.txt"
cp -r "$ROOT/extensions/chromium" "$OUT/chromium-extension"
CONVERT="$(command -v magick || command -v convert)"
"$CONVERT" -size 128x128 -depth 8 "rgba:$ROOT/app/assets/pim_icon.rgba" "$OUT/icons/pro-internet-manager.png"

if [ "${PIM_NO_TOOLS:-0}" != "1" ]; then
    T="$DIST/tools"
    curl -fL -o "$T/yt-dlp" https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux
    curl -fL -o "$T/deno.zip" https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip
    curl -fL -o "$T/ffmpeg.tar.xz" https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz
    unzip -o -q "$T/deno.zip" -d "$T"
    tar -xJf "$T/ffmpeg.tar.xz" -C "$T" --strip-components=2 --wildcards '*/bin/ffmpeg'
    install -m 755 "$T/yt-dlp" "$T/deno" "$T/ffmpeg" "$OUT/"
fi

(cd "$DIST" && tar --owner=0 --group=0 -czf "$NAME.tar.gz" "$NAME")
SHA="$(sha256sum "$DIST/$NAME.tar.gz" | cut -d' ' -f1)"
SIZE="$(stat -c %s "$DIST/$NAME.tar.gz")"
echo "Built $DIST/$NAME.tar.gz"
echo
echo "linux/version.txt for this release (upload the tar.gz to GitHub release tag v$VERSION-linux):"
printf 'version=%s\nfile=%s.tar.gz\ntype=full\nsize=%s\nsha256=%s\n' "$VERSION" "$NAME" "$SIZE" "$SHA"
