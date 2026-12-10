#!/usr/bin/env bash
# Cross-build the Windows app from Linux  ->  dist/TheTimeVortex-SmartHome-<version>.exe
# A single portable exe: no installer. It uses the WebView2 runtime that ships
# with Windows 10/11.
# Missing tools? Run ./setup-deps.sh windows
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh

TARGET=x86_64-pc-windows-msvc

say "Building TheTimeVortex SmartHome $VERSION for Windows…"
# cargo-xwin downloads the MSVC CRT + Windows SDK headers on first use (license accepted here).
export XWIN_ACCEPT_LICENSE=1
# windows-tray: the tray icon (see [features] in src-tauri/Cargo.toml).
cargo tauri build --runner cargo-xwin --target "$TARGET" --no-bundle --features windows-tray

mkdir -p dist
out="dist/TheTimeVortex-SmartHome-${VERSION}.exe"
cp -f "src-tauri/target/$TARGET/release/thetimevortex-smarthome.exe" "$out"
say "Done: $out"
