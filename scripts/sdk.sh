#!/bin/sh
# Run a command inside the GNOME SDK with clang 22 and the stable Rust toolchain.
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec flatpak run --filesystem="$root" --share=network --command=sh \
  --env=PATH=/usr/lib/sdk/llvm22/bin:/usr/lib/sdk/rust-stable/bin:/usr/bin \
  --env=CARGO_HOME="$root/build/cargo-home" \
  --cwd="$PWD" org.gnome.Sdk//51 -c "$*"
