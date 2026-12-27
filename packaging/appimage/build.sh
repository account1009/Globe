#!/bin/sh
# Builds GoBird as build/GoBird-x86_64.AppImage. GTK and what it needs come from the GNOME runtime.
set -e
cd "$(dirname "$(realpath "$0")")/../.."
id=io.github.fastrizwaan.GoBird app=build/AppDir tools=build/tools
runtime=$(flatpak info --show-location org.gnome.Platform//51)/files
# Downloads a file, unless it is there, and checks that it is the one we know. usage: fetch <address> <file> <sha256>
fetch() {
  [ -f "$2" ] || { mkdir -p "$(dirname "$2")"; curl -fsSL "$1" -o "$2.part"; mv "$2.part" "$2"; }
  echo "$3  $2" | sha256sum -c --quiet
}
fetch https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
  $tools/appimagetool ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
  $tools/appimage-runtime 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x $tools/appimagetool

rm -rf $app
packaging/stage.sh $app/usr
scripts/sdk.sh "clang -shared -O2 -fPIC -o $app/usr/lib/libgobird-compat.so packaging/appimage/compat.c"
python3 packaging/appimage/bundle-libs.py $app/usr "$runtime/lib/x86_64-linux-gnu" build/venv/bin/patchelf
# What GTK reads at run time: its icons, and the defaults of GNOME's settings.
mkdir -p $app/usr/share/icons/Adwaita $app/usr/share/glib-2.0/schemas
cp -a "$runtime/share/icons/Adwaita/index.theme" "$runtime/share/icons/Adwaita/symbolic" $app/usr/share/icons/Adwaita/
cp "$runtime/share/glib-2.0/schemas/gschemas.compiled" $app/usr/share/glib-2.0/schemas/
for part in common freedesktop-sdk gnome adwaita-icon-theme; do cp -a "$runtime/share/licenses/$part" $app/usr/share/licenses/; done
chmod -R u+w $app
install -m755 packaging/appimage/AppRun $app/AppRun
cp data/$id.desktop $app/
cp data/icons/hicolor/256x256/apps/$id.png $app/
ln -s $id.png $app/.DirIcon
ARCH=x86_64 $tools/appimagetool --appimage-extract-and-run --no-appstream --runtime-file $tools/appimage-runtime \
  $app build/GoBird-x86_64.AppImage >/dev/null
echo "Made build/GoBird-x86_64.AppImage"
