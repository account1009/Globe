#!/bin/sh
# Builds GoBird as a flatpak in build/flatpak. --install installs it for the current user, --bundle makes one file of it.
set -e
cd "$(dirname "$(realpath "$0")")/../.."
id=io.github.fastrizwaan.GoBird repo=build/repo
[ -d engine/libexec ] && [ -d build/gen ] || { echo "Run scripts/setup-engine.sh first." >&2; exit 1; }
if command -v flatpak-builder >/dev/null; then builder=flatpak-builder; else builder="flatpak run org.flatpak.Builder"; fi
$builder --force-clean --disable-rofiles-fuse --state-dir=build/flatpak-builder --repo=$repo build/flatpak packaging/flatpak/$id.yml
for option; do case $option in
  --bundle) flatpak build-bundle $repo build/GoBird-x86_64.flatpak $id --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
    echo "Made build/GoBird-x86_64.flatpak";;
  --install) flatpak install --user --noninteractive --reinstall "$PWD/$repo" $id;;
esac; done
