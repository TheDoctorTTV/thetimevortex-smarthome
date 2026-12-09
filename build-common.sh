# Shared helpers for the build-*.sh scripts. Sourced by them, not run directly.

say()  { printf '\033[1;35m==>\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31mError:\033[0m %s\n' "$*" >&2; exit 1; }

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
# Needs that aren't listed here (clang, lld, llvm, unzip) have the same name everywhere.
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

# install_cmd <need>...  ->  the command that installs those needs on this distro.
install_cmd() {
  local fam pkgs=() n
  fam=$(distro_family)
  for n in "$@"; do
    # shellcheck disable=SC2207  # package lists are plain space-separated words
    pkgs+=($(pkgs_for "${fam/unknown/arch}" "$n"))
  done
  case "$fam" in
    arch)   echo "sudo pacman -S --needed ${pkgs[*]}" ;;
    debian) echo "sudo apt install ${pkgs[*]}" ;;
    fedora) echo "sudo dnf install ${pkgs[*]}" ;;
    *)      echo "install these with your package manager (Arch names; see https://v2.tauri.app/start/prerequisites/): ${pkgs[*]}" ;;
  esac
}
