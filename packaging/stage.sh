#!/bin/sh
# Builds GoBird, and puts it with its engine into a folder, which both packages are made of. usage: stage.sh <folder>
set -e
cd "$(dirname "$(realpath "$0")")/.."
id=io.github.fastrizwaan.GoBird to=$1
[ -n "$to" ] || { echo "usage: stage.sh <folder>" >&2; exit 1; }
[ -d engine/libexec ] && [ -d build/gen ] || { echo "Run scripts/setup-engine.sh first." >&2; exit 1; }
# The build of the flatpak runs in the SDK already.
if [ -e /.flatpak-info ]; then cargo build --release --locked; else scripts/sdk.sh 'cargo build --release --locked'; fi
mkdir -p "$to/bin" "$to/lib" "$to/share/icons"
# The engine, without its Qt interface, command line tools and files for developers.
cp -a engine/libexec engine/ssl "$to/"
cp -a engine/share/Lagom engine/share/Ladybird engine/share/licenses engine/share/pdfjs "$to/share/"
rm -rf "$to"/share/Lagom/*.cmake "$to"/share/Ladybird/*.cmake
rmdir "$to/share/Ladybird" 2>/dev/null || true
for lib in engine/lib/*; do
  case ${lib##*/} in libQt6*|libedit*|libicutest*|*.prl|*.a|*.la|debug|cmake|pkgconfig) continue;; esac
  cp -a "$lib" "$to/lib/"
done
cp target/release/gobird "$to/bin/"
# Packages have the engine in lib/, so they do not need the path to it in the source tree.
python3 - "$to/bin/gobird" <<'EOF'
import sys
path, extra = sys.argv[1], b":$ORIGIN/../../engine/lib"
data = open(path, "rb").read()
assert data.count(extra) == 1, "unexpected RUNPATH"
open(path, "wb").write(data.replace(extra, bytes(len(extra))))
EOF
install -Dm644 -t "$to/share/licenses/$id" LICENSE LICENSES/*
install -Dm644 -t "$to/share/applications" data/$id.desktop
install -Dm644 -t "$to/share/metainfo" data/$id.metainfo.xml
cp -a data/icons/hicolor "$to/share/icons/"
