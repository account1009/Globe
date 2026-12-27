#!/bin/sh
# Builds GoBird as a flatpak in build/flatpak. --install installs it for the current user, --bundle makes one file of it.
set -e
cd "$(dirname "$(realpath "$0")")/../.."
id=io.github.fastrizwaan.GoBird app=build/flatpak repo=build/repo
rm -rf "$app"
flatpak build-init "$app" $id org.gnome.Sdk org.gnome.Platform 51
packaging/stage.sh "$app/files"
flatpak build-finish "$app" --command=gobird --share=network --share=ipc --socket=wayland --socket=fallback-x11 \
  --socket=pulseaudio --device=dri --filesystem=xdg-download >/dev/null
du -sh "$app/files" | cut -f1
[ $# -gt 0 ] || exit 0
flatpak build-export --disable-sandbox "$repo" "$app" >/dev/null
for option; do case $option in
  --bundle) flatpak build-bundle "$repo" build/GoBird-x86_64.flatpak $id --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
    echo "Made build/GoBird-x86_64.flatpak";;
  --install) flatpak install --user --noninteractive --reinstall "$PWD/$repo" $id;;
esac; done
