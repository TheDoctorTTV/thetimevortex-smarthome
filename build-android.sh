#!/usr/bin/env bash
# Build a signed Android APK  ->  dist/TheTimeVortex-SmartHome-<version>.apk
# Missing tools, SDK or signing key? Run ./setup-deps.sh android
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh   # also sets ANDROID_HOME, NDK_HOME, KS_DIR

find_java || fail "JDK 21 not found. Run ./setup-deps.sh android"
export PATH="$JAVA_HOME/bin:$PATH"
BT="$ANDROID_HOME/build-tools/$BUILD_TOOLS"

# ---------------------------------------------------------------- version
# Gradle reads the APK's versionName/versionCode from tauri.properties. The
# Tauri CLI only writes that file from "version" in tauri.conf.json, which
# this project leaves out (Cargo.toml is the one version), and the file is
# gitignored. Without this, CI builds came out as version "1.0", code 1, and
# Android refused them as a downgrade ("App not installed").
# versionCode uses Tauri's own formula; pre-releases of one version share it.
IFS=. read -r major minor patch <<<"${VERSION%%[-+]*}"
code=$((major * 1000000 + minor * 1000 + patch))
props=src-tauri/gen/android/app/tauri.properties
printf '%s\n' "# Written by build-android.sh from src-tauri/Cargo.toml" \
  "tauri.android.versionName=$VERSION" "tauri.android.versionCode=$code" >"$props"

say "Building TheTimeVortex SmartHome $VERSION (versionCode $code) for Android…"
cargo tauri android build --apk --target aarch64 armv7 x86_64

# ---------------------------------------------------------------- sign
unsigned=$(ls -t src-tauri/gen/android/app/build/outputs/apk/universal/release/*.apk | head -1)
pass=$(grep '^storePassword=' "$KS_DIR/keystore.properties" | cut -d= -f2-)

mkdir -p dist
aligned=$(mktemp --suffix=.apk)
"$BT/zipalign" -p -f 4 "$unsigned" "$aligned"
out="dist/TheTimeVortex-SmartHome-${VERSION}.apk"
"$BT/apksigner" sign --ks "$KS_DIR/release.jks" --ks-key-alias switchboard \
  --ks-pass "pass:$pass" --out "$out" "$aligned"
rm -f "$aligned" "$out.idsig"
say "Done: $out"
