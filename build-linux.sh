#!/usr/bin/env bash
# Build the Linux AppImage  ->  dist/TheTimeVortex-SmartHome-<version>-x86_64.AppImage
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

source ./build-common.sh   # say, fail, install_cmd

VERSION=$(grep -m1 '"version"' src-tauri/tauri.conf.json | sed -E 's/.*"([0-9][^"]*)".*/\1/')

# ---------------------------------------------------------------- prerequisites
command -v cargo >/dev/null || fail "Rust is not installed. Get it from https://rustup.rs"
pkg-config --exists webkit2gtk-4.1 2>/dev/null || fail "Missing system libraries. Run:
  $(install_cmd linux-libs)"
if ! cargo tauri --version >/dev/null 2>&1; then
  say "Installing the Tauri CLI (one-time)…"
  cargo install tauri-cli --version "^2" --locked
fi

# ---------------------------------------------------------------- build
say "Building TheTimeVortex SmartHome $VERSION for Linux (AppImage)…"
# linuxdeploy ships an old 'strip' that chokes on binaries from current Arch toolchains.
export NO_STRIP=true
# Lets linuxdeploy run without FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
cargo tauri build --bundles appimage

# ---------------------------------------------------------------- collect
mkdir -p dist
src=$(ls -t src-tauri/target/release/bundle/appimage/*.AppImage 2>/dev/null | head -1)
[[ -n "$src" ]] || fail "Build finished but no AppImage was found."
out="dist/TheTimeVortex-SmartHome-${VERSION}-x86_64.AppImage"
cp -f "$src" "$out"
chmod +x "$out"
say "Done: $out"
