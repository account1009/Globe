#!/bin/sh
# Lets the bundled libraries in an engine copy find each other wherever the copy is.
# usage: make-relocatable.sh <engine dir> <patchelf>
set -e
n=0
for f in "$1"/lib/*.so*; do
  [ -L "$f" ] && continue
  [ -f "$f" ] || continue
  readelf -d "$f" 2>/dev/null | grep -qE '\((RPATH|RUNPATH)\).*ORIGIN' && continue
  readelf -d "$f" 2>/dev/null | grep -q NEEDED || continue
  chmod u+w "$f"
  "$2" --set-rpath '$ORIGIN' "$f"
  n=$((n+1))
done
echo "patched $n libraries"
