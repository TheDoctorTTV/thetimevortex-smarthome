#!/usr/bin/env bash
# Build the Linux AppImage  ->  dist/TheTimeVortex-SmartHome-<version>-x86_64.AppImage
#
# Builds wherever it's run: on the host, or inside a distrobox/container if
# you enter one first. The AppImage only runs on distros at least as new as
# the machine (glibc) it was built on.
# Missing tools? Run ./setup-deps.sh linux
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh

if ! pkg-config --exists webkit2gtk-4.1 2>/dev/null || ! cargo tauri --version >/dev/null 2>&1; then
  say "Build dependencies missing, installing them…"
  ./setup-deps.sh linux
fi

say "Building TheTimeVortex SmartHome $VERSION for Linux (AppImage)…"
# linuxdeploy ships an old 'strip' that chokes on binaries from current toolchains.
export NO_STRIP=true
# Lets linuxdeploy run without FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1

# linuxdeploy skips libgpg-error, so bundle this machine's copy (see Docs.md).
# Its path differs per distro, so find it here instead of hardcoding it.
gpg_err=""
for f in /usr/lib/x86_64-linux-gnu/libgpg-error.so.0 /usr/lib64/libgpg-error.so.0 \
         /usr/lib/libgpg-error.so.0 /lib/x86_64-linux-gnu/libgpg-error.so.0; do
  [[ -e "$f" ]] && { gpg_err="$f"; break; }
done
[[ -n "$gpg_err" ]] || fail "libgpg-error.so.0 not found"
appimage_cfg='{"bundle":{"linux":{"appimage":{"files":{"/usr/lib/libgpg-error.so.0":"'"$gpg_err"'"}}}}}'

cargo tauri build --bundles appimage --config "$appimage_cfg"

mkdir -p dist
src=$(ls -t src-tauri/target/release/bundle/appimage/*.AppImage | head -1)
out="dist/TheTimeVortex-SmartHome-${VERSION}-x86_64.AppImage"
cp -f "$src" "$out"
chmod +x "$out"
say "Done: $out"
