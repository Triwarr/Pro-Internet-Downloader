#!/usr/bin/env bash
# Puts the built files for Windows, Linux and Mac on one GitHub release (made when it does not exist
# yet) and removes older files from it. Runs in .github/workflows/publish.yml, which has checked the
# signature and the checksums.
# Usage: publish-release.sh <folder with the downloaded artifacts> <small updates: yes|no> <folder with the signature>
set -euo pipefail
WIN="$1/windows-release"; LIN="$1/linux-release"; MAC="$1/macos-release"; PATCH="$2"
V="$(grep -m1 '^version' app/Cargo.toml | cut -d'"' -f2)"
SHA="${RELEASE_SHA:?the commit that was built}"
P="ProInternetManager-$V"
TAR="$P-linux-x86_64.tar.gz"
files=("$WIN/$P-Setup.exe" "$WIN/$P-portable.zip" "$WIN/$P-full.zip" "$LIN/$TAR"
  "$MAC-apple-silicon/$P-macos-apple-silicon.dmg" "$MAC-intel/$P-macos-intel.dmg")
if [ "$PATCH" = yes ]; then files+=("$WIN/$P-patch.zip" "$LIN/$P-linux-x86_64-update.zip"
  "$MAC-apple-silicon/$P-macos-apple-silicon-update.zip" "$MAC-intel/$P-macos-intel-update.zip"); fi
for f in "${files[@]}"; do [ -s "$f" ] || { echo "Missing: $f"; exit 1; }; done
for f in "${files[@]}"; do grep -q "  $(basename "$f")$" "$3/SHA256SUMS.txt" || { echo "Not signed: $f"; exit 1; }; done
files+=("$3/SHA256SUMS.txt" "$3/SHA256SUMS.txt.sig")
NEW="$(awk -v v="Version $V" '{sub(/\r$/,"")} $0==v{on=1;next} /^Version /{on=0} on' app/patchnotes.txt)"
[ -n "$NEW" ] || { echo "No patch notes for $V"; exit 1; }

put() { # tag, title, file with the notes, latest, files...
  local tag="$1" title="$2" notes="$3" latest="$4"; shift 4
  if gh release view "$tag" >/dev/null 2>&1; then
    gh release upload "$tag" "$@" --clobber
    gh release edit "$tag" --title "$title" --notes-file "$notes" >/dev/null
    # remove files of an earlier build that are not part of this one
    gh release view "$tag" --json assets --jq '.assets[].name' | while read -r name; do
      keep=no; for f in "$@"; do [ "$(basename "$f")" = "$name" ] && keep=yes; done
      [ $keep = yes ] || gh release delete-asset "$tag" "$name" --yes
    done
  else
    gh release create "$tag" "$@" --target "$SHA" --title "$title" --notes-file "$notes" --latest="$latest"
  fi
  if [ "$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq .sha)" != "$SHA" ]; then
    gh api -X PATCH "repos/$GITHUB_REPOSITORY/git/refs/tags/$tag" -f sha="$SHA" -F force=true >/dev/null && echo "Tag $tag -> $SHA" || echo "::warning::Tag $tag was not moved"
  fi
  gh release view "$tag" --json tagName,assets --jq '.tagName, (.assets[]|"  \(.name) \(.size)")'
}

cat > /tmp/notes.md <<EOF
| Your computer | Download |
| --- | --- |
| **Windows** | \`$P-Setup.exe\` installs or updates; \`$P-portable.zip\` needs no installation |
| **Linux** (x86_64, made for CachyOS / Arch) | \`$TAR\`: unpack it and run \`./install.sh\` |
| **Mac** with an M1 or newer | \`$P-macos-apple-silicon.dmg\` |
| **Mac** with an Intel processor | \`$P-macos-intel.dmg\` |

Already installed? The app offers this update by itself. The files that end in \`-patch.zip\` and \`-update.zip\` are for that.

Mac, first start: macOS warns that it cannot check the app, because it is not registered with Apple. Click Done, then open System Settings > Privacy & Security and click **Open Anyway**. This is needed once.

### What's new
$NEW
EOF

# Up to 0.4.0 the Linux and Mac apps only look at releases with their own tag. These two carry them
# over to 0.5.0, which reads the shared release. Later versions do not need this.
if [ "$V" = 0.5.0 ]; then
  mkdir -p /tmp/old
  cp "$LIN/$P-linux-x86_64-update.zip" "/tmp/old/$P-linux-x86_64-patch.zip"
  for cpu in apple-silicon intel; do cp "$MAC-$cpu/$P-macos-$cpu-update.zip" "/tmp/old/$P-macos-$cpu-patch.zip"; done
  printf 'Only for the built-in update of Linux version 0.4.0 and older.\n\nNew here? Take the files of [version %s](https://github.com/%s/releases/tag/v%s).\n' "$V" "$GITHUB_REPOSITORY" "$V" > /tmp/linux.md
  sed 's/Linux version/Mac version/' /tmp/linux.md > /tmp/mac.md
  put "v$V-linux" "Update from 0.4.0 and older (Linux)" /tmp/linux.md false "$LIN/$TAR" "/tmp/old/$P-linux-x86_64-patch.zip"
  put "v$V-macos" "Update from 0.4.0 and older (Mac)" /tmp/mac.md false "$MAC-apple-silicon/$P-macos-apple-silicon.dmg" "$MAC-intel/$P-macos-intel.dmg" /tmp/old/*-macos-*.zip
  # The first Linux versions read this file. It stays at 0.5.0.
  printf 'version=%s\nfile=%s\ntype=full\nsize=%s\nsha256=%s\n' "$V" "$TAR" "$(stat -c %s "$LIN/$TAR")" "$(sha256sum "$LIN/$TAR" | cut -d' ' -f1)" > linux/version.txt
  if ! git diff --quiet linux/version.txt; then
    git config user.name "github-actions[bot]"; git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
    git commit -qm "Linux update file for $V" linux/version.txt
    git pull -q --rebase origin main; git push -q origin HEAD:main
  fi
fi
put "v$V" "Pro Internet Manager $V" /tmp/notes.md true "${files[@]}"
