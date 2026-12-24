#!/usr/bin/env bash
# Tests the finished Linux package: install, start, the check on GitHub, a refused update, a complete
# update, a failed update that is rolled back, uninstall. Usage: release_linux.sh <unpacked package>
set -euo pipefail
PKG="$(cd "$1" && pwd)"; TESTS="$(cd "$(dirname "$0")" && pwd)"
export HOME="$(mktemp -d)"; unset XDG_CONFIG_HOME XDG_DATA_HOME
DIR="$HOME/.local/opt/pro-internet-manager"; EXE="$DIR/pro-internet-manager"
LOG="$HOME/.config/Pro Internet Manager/logs/pim.log"
sum() { sha256sum < "$1" | cut -c1-64; }
fail() { echo "FAILED: $1"; tail -25 "$LOG" || true; exit 1; }
bash "$PKG/install.sh"
OLD="$(sum "$EXE")"
for t in yt-dlp deno ffmpeg; do "$DIR/$t" $([ $t = ffmpeg ] && echo -version || echo --version) | sed -n 1p; done

"$EXE" & APP=$!
for i in $(seq 1 20); do sleep 1; curl -sf http://127.0.0.1:18500/ping && break; done
echo; kill -0 $APP || fail "the app does not start"
kill $APP; wait $APP || true; echo "OK: the app starts"

OUT="$("$EXE" --check-update-selftest)"; echo "$OUT" | grep RESULT
echo "$OUT" | grep -Eq 'RESULT: (up to date|update available|check failed: .*(HTTP (403|429)|No release for this system))' || fail "update check on GitHub"
KEY="$(python3 "$TESTS/fake_releases.py" --key)"
for mode in bad forged unsigned good; do
  python3 "$TESTS/fake_releases.py" "$PKG/pro-internet-manager" pro-internet-manager 8766 $mode > "$HOME/want" & FAKE=$!
  sleep 5
  "$EXE" --check-update-selftest=http://127.0.0.1:8766/releases "--test-update-key=$KEY" --apply | grep -E 'DOWNLOAD|APPLY'
  sleep 6; kill $FAKE
  if [ $mode != good ]; then [ "$(sum "$EXE")" = "$OLD" ] || fail "an update was not refused: $mode"; echo "OK: $mode update refused"
  else [ "$(sum "$EXE")" = "$(cat "$HOME/want")" ] || fail "the update was not installed"
    [ -x "$EXE" ] || fail "the updated app is not executable"
    grep -q 'Updater: restarted' "$LOG" || fail "the app was not restarted"; echo "OK: updated and restarted"; fi
done
NOW="$(sum "$EXE")"; touch "$DIR/blocked"
python3 - "$PKG/pro-internet-manager" "$HOME/half.zip" <<'PY'
import hashlib, json, sys, zipfile
app = open(sys.argv[1], "rb").read()
h = lambda b: hashlib.sha256(b).hexdigest()
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("pim-patch.json", json.dumps({"product": "Pro Internet Manager", "version": "9.9.9", "from": "", "files": [
        {"path": "pro-internet-manager", "role": "main", "size": len(app), "sha256": h(app)},
        {"path": "blocked/file", "size": 1, "sha256": h(b"1")}]}))
    z.writestr("pro-internet-manager", app)
    z.writestr("blocked/file", "1")
PY
if "$PKG/pro-internet-manager" --apply-update="$HOME/half.zip" --target="$DIR" --exe-name=pro-internet-manager --from-version=0; then fail "a broken update was reported as applied"; fi
[ "$(sum "$EXE")" = "$NOW" ] && [ -x "$EXE" ] || fail "the old version was not restored"
echo "OK: failed update rolled back"
bash "$DIR/uninstall.sh"; [ ! -e "$EXE" ] || fail "uninstall"
echo "ALL OK"
