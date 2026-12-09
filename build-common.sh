# Shared bits for the build scripts and setup-deps.sh. Sourced, not run directly.

say()  { printf '\033[1;35m==>\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31mError:\033[0m %s\n' "$*" >&2; exit 1; }

VERSION=$(grep -m1 '"version"' src-tauri/tauri.conf.json | sed -E 's/.*"([0-9][^"]*)".*/\1/')

# ---------------------------------------------------------------- Android
NDK_VERSION=27.2.12479018
BUILD_TOOLS=35.0.0
PLATFORM=android-35
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
export NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
KS_DIR=android-keystore

# Android's Gradle plugin needs JDK 17 or 21 (newer ones aren't supported yet).
# Use JAVA_HOME if set, else look for one in /usr/lib/jvm
# (Arch/Fedora: java-21-openjdk, Debian/Ubuntu: java-21-openjdk-amd64).
find_java() {
  [[ -n "${JAVA_HOME:-}" ]] && return 0
  local j
  for j in /usr/lib/jvm/java-21-openjdk* /usr/lib/jvm/java-17-openjdk*; do
    [[ -x "$j/bin/java" ]] && { export JAVA_HOME="$j"; return 0; }
  done
  return 1
}
