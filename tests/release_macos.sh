#!/usr/bin/env bash
# Tests the finished macOS package like a user: install from the DMG, start in the menu bar, a
# download while hidden, open again, start on login, updates, rollback. Usage: release_macos.sh <dmg>
set -euo pipefail
DMG="$1"; TESTS="$(cd "$(dirname "$0")" && pwd)"; ROOT="$(dirname "$TESTS")"
W="$(cd "$(mktemp -d)" && pwd -P)"; APP="$W/Applications/Pro Internet Manager.app"; EXE="$APP/Contents/MacOS/pro-internet-manager"
DATA="$HOME/Library/Application Support/Pro Internet Manager"; LOG="$DATA/logs/pim.log"
CPU=$([ "$(uname -m)" = arm64 ] && echo apple-silicon || echo intel)
sum() { shasum -a 256 "$1" | cut -d' ' -f1; }
pid() { pgrep -f "^$EXE" | head -1 || true; }
shot() { screencapture -x "$W/$1.png" && sips -s format jpeg -s formatOptions 45 -Z 1100 "$W/$1.png" --out "$W/$1.jpg" >/dev/null && echo "SHOT $1 $(base64 < "$W/$1.jpg" | tr -d '\n')" >> "${SHOTS:-/dev/null}" || true; }
fail() { echo "FAILED: $1"; tail -30 "$LOG" || true; shot fail; exit 1; }
windows() { "$W/windows" "$(pid)"; }
expect() { local got=""; for _ in $(seq 1 20); do got="$(windows)"; [ "$got" = "$1" ] && { echo "OK: $2"; return; }; sleep 1; done; fail "$2 (windows and Dock state: $got, expected $1)"; }
quit() { local p; p="$(pid)"; [ -z "$p" ] || kill "$p"; for _ in $(seq 1 20); do [ -z "$(pid)" ] && return; sleep 0.5; done; }
ready() { for _ in $(seq 1 60); do nc -z 127.0.0.1 "$1" 2>/dev/null && return; sleep 1; done; fail "test server on port $1"; }
swiftc -O "$TESTS/mac_windows.swift" -o "$W/windows"

mkdir -p "$W/Applications" "$W/mnt" "$W/downloads" "$DATA"
hdiutil attach -nobrowse -readonly -mountpoint "$W/mnt" "$DMG" >/dev/null
[ -L "$W/mnt/Applications" ] || fail "no Applications link in the DMG"
cp -R "$W/mnt/Pro Internet Manager.app" "$W/Applications/"; hdiutil detach "$W/mnt" >/dev/null
codesign --verify --deep --strict "$APP" || fail "signature"; echo "OK: signature"
for t in "yt-dlp --version" "deno --version" "ffmpeg -version"; do "$APP/Contents/MacOS/"$t | sed -n 1p; done
echo "{\"folder\":\"$W/downloads\"}" > "$DATA/config.json"
xattr -w com.apple.quarantine "0081;00000000;Test;" "$APP/Contents/MacOS/ffmpeg"

# --- hidden in the menu bar, a download like the browser extension sends it
open "$APP" --args --minimized
for _ in $(seq 1 30); do sleep 1; curl -sf http://127.0.0.1:18500/ping >/dev/null && break; done
[ -n "$(pid)" ] || fail "the app does not start"
for _ in $(seq 1 40); do grep -q "Menu bar icon added" "$LOG" && break; sleep 1; done
grep -q "Menu bar icon added" "$LOG" || fail "no menu bar icon"
expect "0 1" "hidden in the menu bar, no Dock icon"
if xattr "$APP/Contents/MacOS/ffmpeg" | grep -q quarantine; then fail "the tools are still marked as downloaded"; fi
WANT="$(python3 "$TESTS/slow_server.py" --sha256)"
python3 "$TESTS/slow_server.py" & SERVER=$!
ready 8765
curl -sf -X POST -H 'Content-Type: application/json' -d '{"url":"http://127.0.0.1:8765/smoke.bin"}' http://127.0.0.1:18500/add; echo
expect "1 1" "progress window opens while hidden"; sleep 1; shot progress
for _ in $(seq 1 60); do [ -f "$W/downloads/smoke.bin" ] && break; sleep 1; done
sleep 1; [ "$(sum "$W/downloads/smoke.bin")" = "$WANT" ] || fail "the downloaded file is wrong"; echo "OK: download"
FIRST="$(pid)"; open "$APP"; expect "2 0" "opening the app again shows the window"; sleep 1; shot main
[ "$(pid)" = "$FIRST" ] || fail "a second copy started"
"$EXE"; [ "$(pid)" = "$FIRST" ] || fail "a second copy started directly"; echo "OK: single instance"
quit; kill $SERVER
if grep -i "panic" "$LOG"; then fail "panic"; fi

# --- start on login
AGENT="$HOME/Library/LaunchAgents/io.github.triwarr.pro-internet-manager.plist"
"$EXE" --autostart-on; plutil -lint "$AGENT"
launchctl bootstrap "gui/$(id -u)" "$AGENT" || fail "launch agent"
sleep 8; [ -n "$(pid)" ] || fail "start on login"; echo "OK: start on login"
launchctl bootout "gui/$(id -u)" "$AGENT" || true; quit
"$EXE" --autostart-off; [ ! -e "$AGENT" ] || fail "launch agent not removed"

# --- updates
OUT="$("$EXE" --check-update-selftest || true)"; echo "$OUT" | grep RESULT
echo "$OUT" | grep -Eq 'RESULT: (up to date|update available|check failed: .*(HTTP (403|429)|No release for this system))' || fail "update check on GitHub"
mkdir "$W/new"; cp -R "$APP" "$W/new/"; NEW="$W/new/Pro Internet Manager.app"
plutil -replace CFBundleShortVersionString -string 9.9.9 "$NEW/Contents/Info.plist"; "$ROOT/macos/sign.sh" "$NEW" 2>/dev/null
python3 "$ROOT/macos/make-patch.py" "$NEW" 9.9.9 "$W/patch.zip"
OLD="$(sum "$EXE")"; UPDATED="$(sum "$NEW/Contents/MacOS/pro-internet-manager")"; [ "$OLD" != "$UPDATED" ]
KEY="$(python3 "$TESTS/fake_releases.py" --key)"
for mode in bad forged unsigned good; do
  python3 "$TESTS/fake_releases.py" "$W/patch.zip" "macos-$CPU" 8766 $mode & FAKE=$!
  ready 8766; "$EXE" --check-update-selftest=http://127.0.0.1:8766/releases "--test-update-key=$KEY" --apply | grep -E 'DOWNLOAD|APPLY' || true
  sleep 8; kill $FAKE
  if [ $mode != good ]; then [ "$(sum "$EXE")" = "$OLD" ] || fail "an update was not refused: $mode"; echo "OK: $mode update refused"
  else [ "$(sum "$EXE")" = "$UPDATED" ] || fail "the update was not installed"
    codesign --verify --deep --strict "$APP" || fail "signature after the update"
    [ "$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")" = 9.9.9 ] || fail "version after the update"
    grep -q 'Updater: restarted' "$LOG" || fail "not restarted"; echo "OK: updated, signature valid, restarted"; fi
done
quit; open "$APP"; expect "1 0" "the updated app starts"; quit
# --- the public 0.4.0 updates itself to this version
curl -fsSL --retry 3 -o "$W/old.dmg" "https://github.com/$GITHUB_REPOSITORY/releases/download/v0.4.0-macos/ProInternetManager-0.4.0-macos-$CPU.dmg"
hdiutil attach -nobrowse -readonly -mountpoint "$W/mnt" "$W/old.dmg" >/dev/null; mkdir "$W/old"; cp -R "$W/mnt/Pro Internet Manager.app" "$W/old/"; hdiutil detach "$W/mnt" >/dev/null
O="$W/old/Pro Internet Manager.app"; cp "$O/Contents/MacOS/pro-internet-manager" "$W/updater"
"$W/updater" --apply-update="$(ls "${DMG%.dmg}"-update.zip)" --target="$O/Contents" --exe-name=MacOS/pro-internet-manager --from-version=0.4.0 || fail "update from 0.4.0"
codesign --verify --deep --strict "$O" || fail "signature after the update from 0.4.0"
"$O/Contents/MacOS/pro-internet-manager" --version-probe && [ ! -e "$HOME/Library/Application Support/Pro Internet Downloader" ] || fail "data folder of 0.4.0"
echo "OK: 0.4.0 updated to this version, signature valid"
touch "$APP/Contents/blocked"
python3 - "$EXE" "$W/half.zip" <<'PY'
import hashlib, json, sys, zipfile
app = open(sys.argv[1], "rb").read() + b"x"
h = lambda b: hashlib.sha256(b).hexdigest()
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("pim-patch.json", json.dumps({"product": "Pro Internet Manager", "version": "9.9.10", "from": "", "files": [
        {"path": "MacOS/pro-internet-manager", "role": "main", "size": len(app), "sha256": h(app)},
        {"path": "blocked/file", "size": 1, "sha256": h(b"1")}]}))
    z.writestr("MacOS/pro-internet-manager", app)
    z.writestr("blocked/file", "1")
PY
if "$NEW/Contents/MacOS/pro-internet-manager" --apply-update="$W/half.zip" --target="$APP/Contents" --exe-name=MacOS/pro-internet-manager --from-version=0; then fail "a broken update was reported as applied"; fi
[ "$(sum "$EXE")" = "$UPDATED" ] || fail "the old version was not restored"; echo "OK: failed update rolled back"
rm "$APP/Contents/blocked"; codesign --verify --deep --strict "$APP" || fail "signature after the rollback"
"$EXE" --version-probe || fail "the app does not start after the rollback"
echo "ALL OK"
