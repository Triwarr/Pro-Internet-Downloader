#!/usr/bin/env bash
# Puts the built files on the three GitHub releases of this version (made when they do not exist yet)
# and removes older files from them. Runs in .github/workflows/release.yml after all tests passed.
# Usage: publish-release.sh <folder with the downloaded artifacts> <patch: yes|no>
set -euo pipefail
WIN="$1/windows-release"; LIN="$1/linux-release"; MAC="$1/macos-release"; PATCH="$2"
V="$(grep -m1 '^version' app/Cargo.toml | cut -d'"' -f2)"
SHA="$(git rev-parse HEAD)"
P="ProInternetManager-$V"
TAR="$P-linux-x86_64.tar.gz"
winfiles=("$WIN/$P-Setup.exe" "$WIN/$P-portable.zip" "$WIN/$P-full.zip")
linfiles=("$LIN/$TAR")
macfiles=("$MAC-apple-silicon/$P-macos-apple-silicon.dmg" "$MAC-intel/$P-macos-intel.dmg")
if [ "$PATCH" = yes ]; then winfiles+=("$WIN/$P-patch.zip"); linfiles+=("$LIN/$P-linux-x86_64-patch.zip")
  macfiles+=("$MAC-apple-silicon/$P-macos-apple-silicon-patch.zip" "$MAC-intel/$P-macos-intel-patch.zip"); fi
for f in "${winfiles[@]}" "${linfiles[@]}" "${macfiles[@]}"; do [ -s "$f" ] || { echo "Missing: $f"; exit 1; }; done
TARSHA="$(sha256sum "$LIN/$TAR" | cut -d' ' -f1)"
NEW="$(awk -v v="Version $V" '{sub(/\r$/,"")} $0==v{on=1;next} /^Version /{on=0} on' app/patchnotes.txt)"
[ -n "$NEW" ] || { echo "No patch notes for $V"; exit 1; }

put() { # tag, title, notes, latest, files...
  local tag="$1" title="$2" notes="$3" latest="$4"; shift 4
  if gh release view "$tag" >/dev/null 2>&1; then
    gh release upload "$tag" "$@" --clobber
    # remove files of an earlier build that are not part of this one
    gh release view "$tag" --json assets --jq '.assets[].name' | while read -r name; do
      keep=no; for f in "$@"; do [ "$(basename "$f")" = "$name" ] && keep=yes; done
      [ $keep = yes ] || gh release delete-asset "$tag" "$name" --yes
    done
  else
    gh release create "$tag" "$@" --target "$SHA" --title "$title" --notes "$notes" --latest="$latest"
  fi
}
put "v$V-linux" "Pro Internet Manager $V (Linux)" "$(printf 'For Linux (x86_64), made for CachyOS / Arch with KDE Plasma.\n\nUnpack `%s` and run `./install.sh`.\n\n### What'"'"'s new\n%s\n\nsha256: `%s`' "$TAR" "$NEW" "$TARSHA")" false "${linfiles[@]}"

# Older Linux versions read this file: keep it equal to the package that is online now.
printf 'version=%s\nfile=%s\ntype=full\nsize=%s\nsha256=%s\n' "$V" "$TAR" "$(stat -c %s "$LIN/$TAR")" "$TARSHA" > linux/version.txt
if ! git diff --quiet linux/version.txt; then
  git config user.name "github-actions[bot]"; git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
  git commit -qm "Linux update file for $V" linux/version.txt
  git pull -q --rebase origin main; git push -q origin HEAD:main
fi
# Checksum in the text of an existing Linux release
gh release view "v$V-linux" --json body --jq .body | sed -E "s/^(sha256: \`)[0-9a-f]{64}/\1$TARSHA/" > /tmp/body.md
gh release edit "v$V-linux" --notes-file /tmp/body.md >/dev/null

put "v$V-macos" "Pro Internet Manager $V (Mac)" "$(printf 'For Mac (macOS 11 or newer).\n\n- **apple-silicon.dmg**: Macs with an M1 or newer\n- **intel.dmg**: Macs with an Intel processor\n\nOpen the file and drag the app to Applications. The first time, macOS warns that it cannot check the app, because it is not registered with Apple: click Done, then open System Settings > Privacy & Security and click **Open Anyway**. This is needed once.\n\n### What'"'"'s new\n%s' "$NEW")" false "${macfiles[@]}"

put "v$V" "Pro Internet Manager $V" "$(printf 'For Windows. **Setup.exe** installs or updates, **portable.zip** needs no installation.\n\n### What'"'"'s new\n%s' "$NEW")" true "${winfiles[@]}"
for tag in "v$V" "v$V-linux" "v$V-macos"; do
  if [ "$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq .sha)" != "$SHA" ]; then
    gh api -X PATCH "repos/$GITHUB_REPOSITORY/git/refs/tags/$tag" -f sha="$SHA" -F force=true >/dev/null && echo "Tag $tag -> $SHA" || echo "::warning::Tag $tag was not moved"
  fi
  gh release view "$tag" --json tagName,assets --jq '.tagName, (.assets[]|"  \(.name) \(.size)")'
done
