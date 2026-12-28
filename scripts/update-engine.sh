#!/bin/sh
# Moves Globe to another release of Ladybird. Run setup-engine.sh afterwards, build, and test.
# usage: update-engine.sh                      moves to the newest release
#        update-engine.sh --check              prints version and commits of the newest release, if Globe has an older one
#        update-engine.sh <version> <commit for x86_64> <commit for aarch64>   moves to this release
set -e
cd "$(dirname "$(realpath "$0")")/.."
have=$(sed -n 's/^version=//p' scripts/setup-engine.sh)
if [ $# = 3 ]; then
  version=$1 x86_64=$2 aarch64=$3
else
  flatpak remotes --columns=name | grep -qx ladybird ||
    flatpak remote-add --user ladybird https://flatpak.ladybird.org/ladybird.flatpakrepo >&2
  info() { LC_ALL=C flatpak remote-info --arch="$1" ladybird org.ladybird.Ladybird; }
  # The title of the commit, "Ladybird 2026.52.0", as the version itself is only known once flatpak has the app's metadata.
  one=$(info x86_64) other=$(info aarch64)
  version=$(echo "$one" | sed -n 's/^ *Subject: Ladybird //p')
  x86_64=$(echo "$one" | sed -n 's/^ *Commit: //p') aarch64=$(echo "$other" | sed -n 's/^ *Commit: //p')
  if ! echo "$other" | grep -qx " *Subject: Ladybird $version"; then
    echo "Ladybird $version is not there for all processors yet." >&2
    exit 0
  fi
fi
echo "$version $x86_64 $aarch64" | grep -qxE '[0-9]+(\.[0-9]+)+( [0-9a-f]{64}){2}' || { echo "This is not a release: $version $x86_64 $aarch64" >&2; exit 1; }
if [ $# != 3 ] && [ "$(printf '%s\n' "$have" "$version" | sort -V | tail -1)" = "$have" ]; then
  echo "Globe has the newest Ladybird, $have." >&2
  exit 0
fi
[ "$1" != --check ] || { echo "$version $x86_64 $aarch64"; exit 0; }
sed -i "s/^version=.*/version=$version/; s/^commit_x86_64=.*/commit_x86_64=$x86_64/; s/^commit_aarch64=.*/commit_aarch64=$aarch64/" scripts/setup-engine.sh
# Not in the tables, as those tell what was measured with the old release.
sed -i "/^|/!s/$(echo "$have" | sed 's/\./\\./g')/$version/g" README.md
# What setup-engine.sh made for the old release.
rm -rf engine third_party/ladybird build/gen
echo "Moved from Ladybird $have to $version."
