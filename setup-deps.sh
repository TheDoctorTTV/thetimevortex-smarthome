#!/usr/bin/env bash
# Check for, and install, everything the build-*.sh scripts need.
# Safe to re-run: anything already present is skipped.
#
# Usage:  ./setup-deps.sh [linux] [windows] [android]    (no arguments = all three)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
source ./build-common.sh

platforms=("$@")
((${#platforms[@]})) || platforms=(linux windows android)

# ================================================================ helpers

# Which family of distro this is: arch, debian (incl. Ubuntu, Mint…), fedora,
# or unknown. Uses ID and ID_LIKE from /etc/os-release, so derivatives such as
# CachyOS (ID_LIKE=arch) or Pop!_OS (ID_LIKE="ubuntu debian") are covered.
distro_family() {
  local ids=""
  [[ -r /etc/os-release ]] && ids=$(. /etc/os-release; echo "${ID:-} ${ID_LIKE:-}")
  case " $ids " in
    *" arch "*)                echo arch ;;
    *" debian "*|*" ubuntu "*) echo debian ;;
    *" fedora "*|*" rhel "*)   echo fedora ;;
    *)                         echo unknown ;;
  esac
}

# Package names for one "need" on one distro family.
# Needs not listed here (clang, lld, llvm, unzip) have the same name everywhere.
pkgs_for() {
  case "$1:$2" in
    arch:linux-libs)   echo "webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool" ;;
    debian:linux-libs) echo "libwebkit2gtk-4.1-dev build-essential pkg-config curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev" ;;
    fedora:linux-libs) echo "webkit2gtk4.1-devel gcc gcc-c++ make pkgconf-pkg-config curl wget file openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel" ;;
    arch:jdk21)        echo "jdk21-openjdk" ;;
    debian:jdk21)      echo "openjdk-21-jdk" ;;
    fedora:jdk21)      echo "java-21-openjdk-devel" ;;
    *)                 echo "$2" ;;
  esac
}

# pkg_install <need>...  ->  installs those needs with this distro's package manager.
pkg_install() {
  local fam pkgs=() n
  fam=$(distro_family)
  for n in "$@"; do
    # shellcheck disable=SC2207  # package lists are plain space-separated words
    pkgs+=($(pkgs_for "${fam/unknown/arch}" "$n"))
  done
  say "Installing: ${pkgs[*]}"
  case "$fam" in
    arch)   sudo pacman -S --needed "${pkgs[@]}" ;;
    debian) sudo apt install "${pkgs[@]}" ;;
    fedora) sudo dnf install "${pkgs[@]}" ;;
    *)      fail "Unknown distro. Install these with your package manager (Arch names; see https://v2.tauri.app/start/prerequisites/): ${pkgs[*]}" ;;
  esac
}

add_rust_targets() {
  local installed t
  installed=$(rustup target list --installed)
  for t in "$@"; do
    grep -qx "$t" <<<"$installed" || { say "Adding Rust target $t…"; rustup target add "$t"; }
  done
}

# ================================================================ every platform
command -v cargo >/dev/null || fail "Rust is not installed. Get it from https://rustup.rs, then re-run."
if ! cargo tauri --version >/dev/null 2>&1; then
  say "Installing the Tauri CLI…"
  cargo install tauri-cli --version "^2" --locked
fi

# ================================================================ linux
setup_linux() {
  say "Checking Linux build dependencies…"
  if [[ -z "${CONTAINER_ID:-}" ]]; then
    # On the host: build-linux.sh builds inside a Debian distrobox, so the
    # host only needs distrobox and a container engine. The box gets its own
    # packages the first time build-linux.sh runs in it.
    command -v distrobox >/dev/null || pkg_install distrobox
    command -v podman >/dev/null || command -v docker >/dev/null || pkg_install podman
  else
    pkg-config --exists webkit2gtk-4.1 2>/dev/null || pkg_install linux-libs
  fi
}

# ================================================================ windows
setup_windows() {
  say "Checking Windows build dependencies…"
  local missing=()
  command -v clang    >/dev/null || missing+=(clang)
  command -v lld-link >/dev/null || missing+=(lld)
  command -v llvm-rc  >/dev/null || missing+=(llvm)
  ((${#missing[@]} == 0)) || pkg_install "${missing[@]}"

  add_rust_targets x86_64-pc-windows-msvc
  if ! cargo xwin --version >/dev/null 2>&1; then
    say "Installing cargo-xwin…"
    cargo install --locked cargo-xwin
  fi
}

# ================================================================ android
setup_android() {
  say "Checking Android build dependencies…"

  # ---- Java
  find_java || { pkg_install jdk21; find_java || fail "JDK 21 installed but not found. Set JAVA_HOME and re-run."; }
  export PATH="$JAVA_HOME/bin:$PATH"

  # ---- Android SDK command-line tools
  local sdkmanager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
  if [[ ! -x "$sdkmanager" ]]; then
    say "Android SDK command-line tools not found in $ANDROID_HOME"
    read -rp "Download them from Google now? [Y/n] " ans
    [[ "${ans:-y}" =~ ^[Yy]$ ]] || fail "Set ANDROID_HOME to an existing SDK, or re-run and answer Y."
    command -v unzip >/dev/null || pkg_install unzip
    # Find the current download link; fall back to a known-good release.
    local zip tmp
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

  # ---- SDK packages
  local need=()
  [[ -d "$ANDROID_HOME/platforms/$PLATFORM" ]]      || need+=("platforms;$PLATFORM")
  [[ -d "$ANDROID_HOME/build-tools/$BUILD_TOOLS" ]] || need+=("build-tools;$BUILD_TOOLS")
  [[ -d "$ANDROID_HOME/platform-tools" ]]           || need+=("platform-tools")
  [[ -d "$NDK_HOME" ]]                              || need+=("ndk;$NDK_VERSION")
  if ((${#need[@]})); then
    say "Installing Android SDK packages: ${need[*]}"
    say "You'll be asked to review and accept Google's SDK licenses."
    "$sdkmanager" --licenses
    "$sdkmanager" "${need[@]}"
  fi

  # ---- Rust targets
  add_rust_targets aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

  # ---- Tauri Android project (has hand edits: see Docs.md, never regenerated if present)
  if [[ ! -d src-tauri/gen/android ]]; then
    say "Generating the Android project…"
    cargo tauri android init
    cargo tauri icon src-tauri/app-icon.png
  fi

  # ---- Release signing key
  if [[ ! -f "$KS_DIR/release.jks" ]]; then
    say "Creating a release signing key in $KS_DIR/ (back this folder up!)"
    mkdir -p "$KS_DIR"
    local pass
    pass=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 24)
    keytool -genkeypair -keystore "$KS_DIR/release.jks" -alias switchboard -keyalg RSA -keysize 4096 \
      -validity 36500 -storepass "$pass" -keypass "$pass" \
      -dname "CN=TheTimeVortex SmartHome, O=TheDoctorTTV" >/dev/null
    printf 'storePassword=%s\nkeyAlias=switchboard\n' "$pass" >"$KS_DIR/keystore.properties"
    chmod 600 "$KS_DIR/release.jks" "$KS_DIR/keystore.properties"
  fi
}

# ================================================================ run
for p in "${platforms[@]}"; do
  case "$p" in
    linux|windows|android) "setup_$p" ;;
    *) fail "Unknown platform '$p'. Use: linux, windows, android" ;;
  esac
done
say "All set. Build with ./build-<platform>.sh or ./build-all.sh"
