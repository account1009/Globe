#!/bin/sh
# Moves GoBird to another release of Ladybird. Run setup-engine.sh afterwards, build, and test.
# usage: update-engine.sh                      moves to the newest release
#        update-engine.sh --check              prints version and commit of the newest release, if GoBird has an older one
#        update-engine.sh <version> <commit>   moves to this release
set -e
cd "$(dirname "$(realpath "$0")")/.."
have=$(sed -n 's/^version=//p' scripts/setup-engine.sh)
if [ $# = 2 ]; then
  version=$1 commit=$2
else
  flatpak remotes --columns=name | grep -qx ladybird ||
    flatpak remote-add --user ladybird https://flatpak.ladybird.org/ladybird.flatpakrepo >&2
  info=$(LC_ALL=C flatpak remote-info ladybird org.ladybird.Ladybird)
  # The title of the commit, "Ladybird 2026.52.0", as the version itself is only known once flatpak has the app's metadata.
  version=$(echo "$info" | sed -n 's/^ *Subject: Ladybird //p') commit=$(echo "$info" | sed -n 's/^ *Commit: //p')
fi
echo "$version $commit" | grep -qxE '[0-9]+(\.[0-9]+)+ [0-9a-f]{64}' || { echo "This is not a release: $version $commit" >&2; exit 1; }
if [ $# != 2 ] && [ "$(printf '%s\n' "$have" "$version" | sort -V | tail -1)" = "$have" ]; then
  echo "GoBird has the newest Ladybird, $have." >&2
  exit 0
fi
[ "$1" != --check ] || { echo "$version $commit"; exit 0; }
sed -i "s/^version=.*/version=$version/; s/^commit=[0-9a-f]*/commit=$commit/" scripts/setup-engine.sh
sed -i "s/$(echo "$have" | sed 's/\./\\./g')/$version/g" README.md
# What setup-engine.sh made for the old release.
rm -rf engine third_party/ladybird build/gen
echo "Moved from Ladybird $have to $version."
