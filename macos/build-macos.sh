#!/usr/bin/env bash
# Builds the macOS release for the processor of this Mac (Apple silicon or Intel):
#   macos/dist/ProInternetManager-<version>-macos-<cpu>.dmg         the app, to drag to Applications
#   macos/dist/ProInternetManager-<version>-macos-<cpu>-update.zip  small update for the built-in updater
# Needs: Xcode command line tools, Rust (stable), python3.
# The tools have fixed versions: a patch only fits when they did not change. After changing one,
# publish without patches (patch=no in installer/release-request.txt).
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; ROOT="$(dirname "$HERE")"
VERSION="$(grep -m1 '^version' "$ROOT/app/Cargo.toml" | cut -d'"' -f2)"
YTDLP=2026.12.12; YTDLP_SHA=1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619
DENO=2.9.9
if [ "$(uname -m)" = arm64 ]; then
  CPU=apple-silicon
  DENO_CPU=aarch64; DENO_SHA=09a92f9c78ae8f6215631156dd5585f038aa81f9e20d185d6f8a7dcfe925e17f
  FFMPEG=arm64/1795207104_9.1; FFMPEG_SHA=1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1
else
  CPU=intel
  DENO_CPU=x86_64; DENO_SHA=a9b39ef1fb1839eb3a5c37573f3967ce43be4ea0cc0592cacec7a924b2f9e6cb
  FFMPEG=amd64/1795212433_9.1; FFMPEG_SHA=35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e
fi
DIST="$HERE/dist"; T="$DIST/tools"; NAME="ProInternetManager-$VERSION-macos-$CPU"
STAGE="$DIST/stage"; APP="$STAGE/Pro Internet Manager.app"
export MACOSX_DEPLOYMENT_TARGET=11.0

(cd "$ROOT/app" && cargo build --release --locked)

rm -rf "$DIST"; mkdir -p "$T" "$APP/Contents/MacOS" "$APP/Contents/Resources"
get() { # url, sha256, file
  curl -fsSL --retry 3 -o "$3" "$1"
  local sum; sum="$(shasum -a 256 "$3" | cut -d' ' -f1)"; echo "$(basename "$3") $sum"
  [ "$sum" = "$2" ] || { echo "Wrong checksum: $1"; exit 1; }
}
get "https://github.com/yt-dlp/yt-dlp/releases/download/$YTDLP/yt-dlp_macos" $YTDLP_SHA "$T/yt-dlp"
get "https://github.com/denoland/deno/releases/download/v$DENO/deno-$DENO_CPU-apple-darwin.zip" $DENO_SHA "$T/deno.zip"
get "https://ffmpeg.martin-riedl.de/download/macos/$FFMPEG/ffmpeg.zip" $FFMPEG_SHA "$T/ffmpeg.zip"
unzip -oq "$T/deno.zip" -d "$T"; unzip -oq "$T/ffmpeg.zip" -d "$T"
install -m 755 "$T/yt-dlp" "$T/deno" "$T/ffmpeg" "$APP/Contents/MacOS/"
install -m 755 "$ROOT/app/target/release/rust-download-manager" "$APP/Contents/MacOS/pro-internet-manager"
strip "$APP/Contents/MacOS/pro-internet-manager"
sed "s/{VERSION}/$VERSION/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"; plutil -lint "$APP/Contents/Info.plist"
cp "$ROOT/app/assets/ProInternetManager.icns" "$ROOT/LICENSE" "$HERE/NOTICE.txt" "$APP/Contents/Resources/"
cp -R "$ROOT/extensions/chromium" "$APP/Contents/Resources/chromium-extension"
"$HERE/sign.sh" "$APP"
python3 "$HERE/make-patch.py" "$APP" "$VERSION" "$DIST/$NAME-update.zip"

ln -s /Applications "$STAGE/Applications"
cp "$HERE/README.txt" "$STAGE/Read me first.txt"
for try in 1 2 3 4 5; do # hdiutil is sometimes "busy"
  hdiutil create -volname "Pro Internet Manager $VERSION" -srcfolder "$STAGE" -format UDZO -ov "$DIST/$NAME.dmg" && break
  [ $try = 5 ] && exit 1; sleep 5
done
shasum -a 256 "$DIST"/*.dmg "$DIST"/*.zip
