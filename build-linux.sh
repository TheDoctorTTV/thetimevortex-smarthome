#!/usr/bin/env bash
# Build the Linux AppImage  ->  dist/TheTimeVortex-SmartHome-<version>-x86_64.AppImage
# Missing tools? Run ./setup-deps.sh linux
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh

say "Building TheTimeVortex SmartHome $VERSION for Linux (AppImage)…"
# linuxdeploy ships an old 'strip' that chokes on binaries from current Arch toolchains.
export NO_STRIP=true
# Lets linuxdeploy run without FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
cargo tauri build --bundles appimage

mkdir -p dist
src=$(ls -t src-tauri/target/release/bundle/appimage/*.AppImage | head -1)
out="dist/TheTimeVortex-SmartHome-${VERSION}-x86_64.AppImage"
cp -f "$src" "$out"
chmod +x "$out"
say "Done: $out"
