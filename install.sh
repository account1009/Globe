#!/bin/sh
# Installs Globe as a flatpak for the current user. Run it again to update, after "git pull".
# usage: install.sh                  builds it from this source, with everything that needs
#        install.sh <file.flatpak>   installs a downloaded or already built package
#        install.sh --uninstall      removes it, and keeps your bookmarks, history and settings
set -e
root=$(dirname "$(realpath "$0")")
id=io.github.fastrizwaan.Globe
die() { echo "$1" >&2; exit 1; }
[ "$(id -u)" != 0 ] || die "Please run this as your own user, not as root."
command -v flatpak >/dev/null || die "This needs flatpak, see https://flatpak.org/setup"

case $1 in
  -h|--help) sed -n '2,5s/^# //p' "$0"; exit 0;;
  --uninstall) exec flatpak uninstall --user $id;;
  -*) die "There is no option $1, see install.sh --help";;
esac

flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
if [ -n "$1" ]; then
  [ -f "$1" ] || die "There is no file $1"
  flatpak install --user --noninteractive --or-update --bundle "$1"
else
  case $(uname -m) in x86_64|aarch64) ;; *) die "Globe only works on 64-bit Intel, AMD and ARM processors.";; esac
  for tool in git python3 readelf; do command -v $tool >/dev/null || die "Building Globe needs $tool."; done
  cd "$root"
  for part in org.gnome.Platform//51 org.gnome.Sdk//51 \
    org.freedesktop.Sdk.Extension.llvm22//26.08 org.freedesktop.Sdk.Extension.rust-stable//26.08; do
    flatpak info $part >/dev/null 2>&1 || flatpak install --user --noninteractive flathub $part
  done
  command -v flatpak-builder >/dev/null || flatpak info org.flatpak.Builder >/dev/null 2>&1 ||
    flatpak install --user --noninteractive flathub org.flatpak.Builder
  scripts/setup-engine.sh --get-engine
  packaging/flatpak/build.sh --install
fi
echo "Globe is installed. Start it from your applications, or with: flatpak run $id"
