#!/bin/sh
# usage: gen-url-ffi.sh <ladybird source dir> <output dir>; runs inside the SDK
set -e
d="$2/Libraries/LibURL"; mkdir -p "$d"
"${CBINDGEN:-build/tools/bin/cbindgen}" --config "$1/Libraries/LibURL/Rust/cbindgen.toml" \
  --output "$d/RustFFI.h" "$1/Libraries/LibURL/Rust"
