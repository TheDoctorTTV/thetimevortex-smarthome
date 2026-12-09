#!/usr/bin/env bash
# Build a signed Android APK  ->  dist/TheTimeVortex-SmartHome-<version>.apk
#
# First run sets things up: Android SDK + NDK (in ~/Android/Sdk unless
# ANDROID_HOME is set), Rust Android targets, the Tauri Android project, and a
# release signing key in ./android-keystore/ (gitignored). BACK UP that folder:
# Android only installs updates signed with the same key.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

source ./build-common.sh   # say, fail, install_cmd

VERSION=$(grep -m1 '"version"' src-tauri/tauri.conf.json | sed -E 's/.*"([0-9][^"]*)".*/\1/')
NDK_VERSION=27.2.12479018
BUILD_TOOLS=35.0.0
PLATFORM=android-35
RUST_TARGETS=(aarch64-linux-android armv7-linux-androideabi x86_64-linux-android)
TAURI_TARGETS=(aarch64 armv7 x86_64)

# ---------------------------------------------------------------- Java
# Android's Gradle plugin needs JDK 17 or 21; newer JDKs (e.g. 25) aren't supported yet.
if [[ -z "${JAVA_HOME:-}" ]]; then
  # Arch/Fedora: java-21-openjdk, Debian/Ubuntu: java-21-openjdk-amd64 (or -arm64…)
  for j in /usr/lib/jvm/java-21-openjdk* /usr/lib/jvm/java-17-openjdk*; do
    [[ -x "$j/bin/java" ]] && { export JAVA_HOME="$j"; break; }
  done
fi
[[ -n "${JAVA_HOME:-}" ]] || fail "JDK 21 is needed. Run:  $(install_cmd jdk21)"
export PATH="$JAVA_HOME/bin:$PATH"

# ---------------------------------------------------------------- Android SDK
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"

if [[ ! -x "$SDKMANAGER" ]]; then
  say "Android SDK command-line tools not found in $ANDROID_HOME"
  read -rp "Download them from Google now? [Y/n] " ans
  [[ "${ans:-y}" =~ ^[Yy]$ ]] || fail "Set ANDROID_HOME to an existing SDK, or re-run and answer Y."
  command -v unzip >/dev/null || fail "unzip is needed. Run:  $(install_cmd unzip)"
  # Find the current download link; fall back to a known-good release.
  zip=$(curl -fsSL https://developer.android.com/studio 2>/dev/null \
        | grep -oE 'commandlinetools-linux-[0-9]+_latest\.zip' | head -1 || true)
  zip=${zip:-commandlinetools-linux-11076708_latest.zip}
  tmp=$(mktemp -d)
  curl -fL --progress-bar -o "$tmp/tools.zip" "https://dl.google.com/android/repository/$zip"
  unzip -q "$tmp/tools.zip" -d "$tmp"
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  rm -rf "$ANDROID_HOME/cmdline-tools/latest"
  mv "$tmp/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  rm -rf "$tmp"
fi

need_pkgs=()
[[ -d "$ANDROID_HOME/platforms/$PLATFORM" ]]         || need_pkgs+=("platforms;$PLATFORM")
[[ -d "$ANDROID_HOME/build-tools/$BUILD_TOOLS" ]]    || need_pkgs+=("build-tools;$BUILD_TOOLS")
[[ -d "$ANDROID_HOME/platform-tools" ]]              || need_pkgs+=("platform-tools")
[[ -d "$ANDROID_HOME/ndk/$NDK_VERSION" ]]            || need_pkgs+=("ndk;$NDK_VERSION")
if ((${#need_pkgs[@]})); then
  say "Installing Android SDK packages: ${need_pkgs[*]}"
  say "You'll be asked to review and accept Google's SDK licenses."
  "$SDKMANAGER" --licenses
  "$SDKMANAGER" "${need_pkgs[@]}"
fi
export NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
BT="$ANDROID_HOME/build-tools/$BUILD_TOOLS"

# ---------------------------------------------------------------- Rust + Tauri
command -v cargo >/dev/null || fail "Rust is not installed. Get it from https://rustup.rs"
installed=$(rustup target list --installed)
for t in "${RUST_TARGETS[@]}"; do
  grep -qx "$t" <<<"$installed" || { say "Adding Rust target $t…"; rustup target add "$t"; }
done
if ! cargo tauri --version >/dev/null 2>&1; then
  say "Installing the Tauri CLI (one-time)…"
  cargo install tauri-cli --version "^2" --locked
fi

if [[ ! -d src-tauri/gen/android ]]; then
  say "Generating the Android project (one-time)…"
  cargo tauri android init
  say "Generating Android launcher icons…"
  cargo tauri icon src-tauri/app-icon.png
fi

# ---------------------------------------------------------------- build
say "Building TheTimeVortex SmartHome $VERSION for Android…"
cargo tauri android build --apk --target "${TAURI_TARGETS[@]}"

unsigned=$(ls -t src-tauri/gen/android/app/build/outputs/apk/universal/release/*.apk 2>/dev/null | head -1)
[[ -n "$unsigned" ]] || fail "Build finished but no APK was found."

# ---------------------------------------------------------------- sign
KS_DIR=android-keystore
KS="$KS_DIR/release.jks"
KS_PROPS="$KS_DIR/keystore.properties"
if [[ ! -f "$KS" ]]; then
  say "Creating a release signing key in $KS_DIR/ (back this folder up!)"
  mkdir -p "$KS_DIR"
  pass=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 24)
  keytool -genkeypair -keystore "$KS" -alias switchboard -keyalg RSA -keysize 4096 \
    -validity 36500 -storepass "$pass" -keypass "$pass" \
    -dname "CN=TheTimeVortex SmartHome, O=TheDoctorTTV" >/dev/null
  printf 'storePassword=%s\nkeyAlias=switchboard\n' "$pass" >"$KS_PROPS"
  chmod 600 "$KS" "$KS_PROPS"
fi
pass=$(grep '^storePassword=' "$KS_PROPS" | cut -d= -f2-)

mkdir -p dist
aligned=$(mktemp --suffix=.apk)
"$BT/zipalign" -p -f 4 "$unsigned" "$aligned"
out="dist/TheTimeVortex-SmartHome-${VERSION}.apk"
"$BT/apksigner" sign --ks "$KS" --ks-key-alias switchboard --ks-pass "pass:$pass" --out "$out" "$aligned"
rm -f "$aligned" "$out.idsig"
say "Done: $out"
