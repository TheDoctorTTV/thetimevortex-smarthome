#!/usr/bin/env bash
# Cross-build the Windows app from Linux  ->  dist/TheTimeVortex-SmartHome-<version>.exe
# A single portable exe: no installer. It uses the WebView2 runtime that ships
# with Windows 10/11.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

source ./build-common.sh   # say, fail, install_cmd

VERSION=$(grep -m1 '"version"' src-tauri/tauri.conf.json | sed -E 's/.*"([0-9][^"]*)".*/\1/')
TARGET=x86_64-pc-windows-msvc

# ---------------------------------------------------------------- prerequisites
command -v cargo >/dev/null || fail "Rust is not installed. Get it from https://rustup.rs"
missing=()
command -v clang    >/dev/null || missing+=(clang)
command -v lld-link >/dev/null || missing+=(lld)
command -v llvm-rc  >/dev/null || missing+=(llvm)
((${#missing[@]} == 0)) || fail "Missing tools. Run:  $(install_cmd "${missing[@]}")"

rustup target list --installed | grep -qx "$TARGET" || { say "Adding Rust target $TARGET…"; rustup target add "$TARGET"; }
if ! cargo xwin --version >/dev/null 2>&1; then
  say "Installing cargo-xwin (one-time)…"
  cargo install --locked cargo-xwin
fi
if ! cargo tauri --version >/dev/null 2>&1; then
  say "Installing the Tauri CLI (one-time)…"
  cargo install tauri-cli --version "^2" --locked
fi

# ---------------------------------------------------------------- build
say "Building TheTimeVortex SmartHome $VERSION for Windows…"
# cargo-xwin downloads the MSVC CRT + Windows SDK headers on first use (license accepted here).
export XWIN_ACCEPT_LICENSE=1
cargo tauri build --runner cargo-xwin --target "$TARGET" --no-bundle

# ---------------------------------------------------------------- collect
mkdir -p dist
rel="src-tauri/target/$TARGET/release"
exe=$(ls -t "$rel"/thetimevortex-smarthome.exe 2>/dev/null | head -1 || true)
[[ -n "$exe" ]] || fail "Build finished but no .exe was found."
out="dist/TheTimeVortex-SmartHome-${VERSION}.exe"
cp -f "$exe" "$out"
say "Done: $out"
