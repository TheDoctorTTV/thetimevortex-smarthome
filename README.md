# TheTimeVortex SmartHome

Control your smart home devices straight over your local network. The app
never needs to talk to cloud or third-party servers to control them. Tuya
(Smart Life) devices need an optional one-time key import; after that,
everything stays local.

Runs on **Windows**, **Linux** (AppImage) and **Android**.

## Features

- One-tap power buttons for every device, plus **All on / All off**
- Live power draw for plugs with energy monitoring
- **Scan network** finds your devices' IP addresses automatically
- One-time **import from the Tuya cloud** fetches every Tuya device's ID and local key
- Supports Tuya local protocol **3.3, 3.4 and 3.5** (detected automatically)
- Supports **TP-Link Kasa** bulbs, light strips and plugs on their local protocol (no login needed), with brightness, white temperature and color for lights
- 10 color themes and auto-refresh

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
5. In TheTimeVortex SmartHome, go to **About → ⚙ Settings → Import from Tuya cloud**. Paste both values,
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

The build scripts only build. Install what they need once, with
[Rust](https://rustup.rs) already installed (Arch, Debian/Ubuntu or Fedora):

```bash
./setup-deps.sh                 # all platforms
./setup-deps.sh linux android   # or just some
```

The Linux build runs inside a Debian 13 [distrobox](https://distrobox.it)
so the AppImage works on older distros too. `build-linux.sh` creates the box
the first time it runs.

The Windows build is a single portable `.exe`. It uses the
WebView2 runtime that ships with Windows 10 and 11.

For Android, `setup-deps.sh` downloads the Android SDK and NDK into
`~/Android/Sdk` (it asks first) and creates a signing key in
`android-keystore/`. **Back that folder up.** Android only installs updates
signed with the same key. See [Docs.md](Docs.md#build-scripts) for details.