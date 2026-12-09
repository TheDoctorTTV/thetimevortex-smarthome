#!/usr/bin/env bash
# Build every platform: Linux AppImage, Windows .exe and Android .apk -> dist/
# Stops at the first build that fails.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

./build-linux.sh
./build-windows.sh
./build-android.sh

printf '\033[1;35m==>\033[0m All builds done. Output is in dist/\n'
