#!/usr/bin/env bash
# Signs the app without an Apple Developer account ("ad hoc"). Apple silicon requires a signature to
# run anything; without a paid account macOS still warns once at the first start.
set -euo pipefail
APP="$1"
for tool in yt-dlp deno ffmpeg; do codesign --verify "$APP/Contents/MacOS/$tool" 2>/dev/null || codesign --force --sign - "$APP/Contents/MacOS/$tool"; done
codesign --force --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"
