#!/bin/bash
# Builds and runs `scripts/display-guard.m`.
#
# The tool prints the displays, the Spaces of every display, the active
# Space and the windows that cover a whole display. It only reads; it never
# shows anything.
#
# Usage: scripts/display-guard.sh [window-id]
set -euo pipefail
cd "$(dirname "$0")/.."

binary=src-tauri/target/tools/display-guard
mkdir -p src-tauri/target/tools
if [[ ! -x "$binary" || scripts/display-guard.m -nt "$binary" ]]; then
    CLANG_MODULE_CACHE_PATH="$PWD/src-tauri/target/tools/modcache" \
        clang -fobjc-arc -O2 \
        -framework AppKit -framework CoreGraphics -framework Foundation \
        scripts/display-guard.m -o "$binary"
fi

exec "$binary" "$@"
