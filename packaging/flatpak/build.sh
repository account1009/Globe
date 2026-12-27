#!/bin/sh
# Builds GoBird as a flatpak in build/flatpak. --install installs it for the current user, --bundle makes one file of it.
# --tarball packs the files of the app, for FlatPark and others who package it. The name inside must stay "gobird".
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
  --tarball) version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    tar -C build/flatpak --transform 's,^files,gobird,S' --exclude=files/manifest.json --exclude=files/share/app-info \
      --sort=name --owner=0 --group=0 --numeric-owner -c files | xz -T0 > "build/gobird-$version-x86_64.tar.xz"
    echo "Made build/gobird-$version-x86_64.tar.xz";;
esac; done
