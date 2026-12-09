# TheTimeVortex SmartHome

Turn your **Smart Life / Tuya** smart plugs on and off straight over your Wi-Fi.
After a one-time setup, nothing goes through the cloud.

Runs on **Windows**, **Linux** (AppImage) and **Android**.

## Features

- One-tap power buttons for every plug, plus **All on / All off**
- Live power draw for plugs with energy monitoring
- **Scan network** finds your plugs' IP addresses automatically
- One-time **import from the Tuya cloud** fetches every plug's ID and local key
- Supports Tuya local protocol **3.3, 3.4 and 3.5** (detected automatically)
- 10 color themes, a log console and auto-refresh

## Setting up your plugs

Every Tuya plug has a **device ID** and a 16-character **local key**, which is
used to encrypt local traffic. The Smart Life app doesn't show the key, so it
has to be fetched once from Tuya's developer cloud:

1. Create a free account at <https://iot.tuya.com>.
2. **Cloud → Development → Create Cloud Project.** Choose "Smart Home" and the
   data center for your region.
3. In the project, go to **Devices → Link App Account → Add App Account**, then
   scan the QR code with Smart Life (Me tab → scan icon, top right).
4. Copy the **Access ID** and **Access Secret** from the project's Overview page.
5. In TheTimeVortex SmartHome, go to **Devices → Import from Tuya cloud**. Paste both values,
   pick your region and enter one plug's device ID (Smart Life → open the plug →
   ✎ → Device Information → Virtual ID). Then press **Import devices**.

TheTimeVortex SmartHome imports every device on the account, then scans your network to
find each one's IP address. The Access Secret is never saved.

> If a plug is removed and paired again in Smart Life, its local key changes.
> Import again to pick up the new key.

You can also add a device manually if you already have its ID and key (for
example from `tinytuya wizard`).

## Building

The app is built with [Tauri 2](https://tauri.app). The Rust backend is in
`src-tauri/` and the HTML/CSS/JS UI is in `ui/`. All three platforms build from Linux:

| Script               | Output                                                            |
|----------------------|-------------------------------------------------------------------|
| `./build-linux.sh`   | `dist/TheTimeVortex-SmartHome-<ver>-x86_64.AppImage`              |
| `./build-windows.sh` | `dist/TheTimeVortex-SmartHome-<ver>.exe` (portable, no installer) |
| `./build-android.sh` | `dist/TheTimeVortex-SmartHome-<ver>.apk` (signed)                 |
| `./build-all.sh`     | All three of the above, one after another                         |

Each script checks its prerequisites and prints the command to install
anything missing for your distro (Arch, Debian/Ubuntu or Fedora). The one-time
setup:

```bash
# Arch / CachyOS
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool clang lld llvm unzip jdk21-openjdk
# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-dev build-essential pkg-config curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev clang lld llvm unzip openjdk-21-jdk
# Fedora
sudo dnf install webkit2gtk4.1-devel gcc gcc-c++ make pkgconf-pkg-config curl wget file openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel clang lld llvm unzip java-21-openjdk-devel
```

The Windows build is a single portable `.exe`, with no installer. It uses the
WebView2 runtime that ships with Windows 10 and 11.

On first run, `build-android.sh` downloads the Android SDK and NDK into
`~/Android/Sdk` (it asks first) and creates a signing key in
`android-keystore/`. **Back that folder up.** Android only installs updates
signed with the same key.

To preview just the UI in a browser with demo data, serve the `ui/` folder
(for example `python3 -m http.server -d ui 5174`). Without the Tauri backend,
the page falls back to a built-in demo.

## Changing the name, version or GitHub repo

- Name, version and identifier: `src-tauri/tauri.conf.json` (keep `version` in
  sync with `src-tauri/Cargo.toml`)
- Repository used by *Check for updates*: `REPO` in `src-tauri/src/lib.rs`
