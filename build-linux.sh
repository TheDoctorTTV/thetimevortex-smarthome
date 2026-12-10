#!/usr/bin/env bash
# Build the Linux AppImage  ->  dist/TheTimeVortex-SmartHome-<version>-x86_64.AppImage
#
# The AppImage bundles libraries from the machine it's built on, so it only
# runs on distros at least as new as that machine. To keep one fixed baseline,
# the build always runs inside a Debian 13 (trixie) distrobox, created the
# first time if it doesn't exist. Run it from the host as usual.
# Other box name?  BOX=<name> ./build-linux.sh
# Missing tools? Run ./setup-deps.sh linux
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh

BOX="${BOX:-Debian}"
BOX_IMAGE=quay.io/toolbx-images/debian-toolbox:13

# ---------------------------------------------------------------- on the host
# distrobox sets CONTAINER_ID inside a box. Not set = we're on the host.
if [[ -z "${CONTAINER_ID:-}" ]]; then
  command -v distrobox >/dev/null || fail "distrobox not found. Run ./setup-deps.sh linux"
  if ! distrobox list --no-color 2>/dev/null | awk -F'|' 'NR>1 {gsub(/ /,"",$2); print $2}' | grep -qx "$BOX"; then
    say "Creating the '$BOX' distrobox ($BOX_IMAGE)…"
    distrobox create --yes --name "$BOX" --image "$BOX_IMAGE"
  fi
  # distrobox shares $HOME, so the project is at the same path inside the box.
  # It also starts the box if it's stopped.
  say "Building inside the '$BOX' distrobox…"
  exec distrobox enter "$BOX" -- "$PWD/build-linux.sh" "$@"
fi

# ---------------------------------------------------------------- in the box
if ! pkg-config --exists webkit2gtk-4.1 2>/dev/null || ! cargo tauri --version >/dev/null 2>&1; then
  say "Build dependencies missing in the box, installing them…"
  ./setup-deps.sh linux
fi

say "Building TheTimeVortex SmartHome $VERSION for Linux (AppImage)…"
# linuxdeploy ships an old 'strip' that chokes on binaries from current toolchains.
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
