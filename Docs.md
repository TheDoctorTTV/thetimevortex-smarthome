# TheTimeVortex SmartHome: Docs

## UI layout

The UI (`ui/index.html`, `ui/style.css`, `ui/app.js`) uses one layout for
every platform. CSS rearranges it based on the screen width:

| Width        | Navigation                         | Home tiles     |
|--------------|------------------------------------|----------------|
| > 720 px     | Sidebar on the left (`.nav`)       | Auto-fill grid |
| ≤ 720 px     | Bottom tab bar (same `.nav` element) | 2 per row    |

- **Navigation.** `.nav` holds the brand and the five `.nav-item` buttons
  (Home, Devices, Settings, Console, About). On desktop it's a sticky sidebar,
  and the active item is an accent pill. On mobile it's fixed to the bottom,
  and the active item's icon sits in a small accent pill. The brand is hidden
  on mobile. `showPage()` in `app.js` switches pages.
- **Page layout.** Every page starts with a `.section-head`, a 3-column grid:
  the title (and any status pill) is centered in `.title`, and page actions
  such as Home's refresh button sit in `.head-end` in the top-right corner.
  Everything below goes in a `.body` column (max 880 px), centered.
- **Home.** Modeled on the Smart Life home screen: a centered title with the
  refresh button in the top-right corner, then a centered grid of tiles.
  - The first tile is the **summary** (plugs on, power draw, status, last
    refresh). It's tinted with the theme accent.
  - Each plug gets a tile with an outlet badge (top left), a power button
    (top right), and the name and state at the bottom.
  - `#plug-grid` uses `display: contents`, so the plug tiles share one grid
    with the summary tile (`#tiles`).
  - Tiles are a fixed 200 px wide (`justify-content: center`), so a few plugs
    sit in the middle instead of filling the left side. On mobile, tiles are
    two per row at full width.
  - **All off / All on** sit centered below the grid and are hidden when
    there are no devices.
- **Devices.** The device list, Scan network / Add manually, and sharing.
- **Settings.** Each section is a collapsible `<details class="card">`:
  Theme, General, Network scan, and Import from Tuya cloud. The collapsed
  header shows the current value where it helps (theme name, scan interval).
  Which cards are open is kept in `localStorage` (`settings-open`). It's
  specific to each install and isn't saved to the config file. The cloud import
  lives here and not on its own tab: it's a one-time setup, and a sixth tab
  would crowd the mobile bottom bar. After an import, the app switches to
  Devices and runs a scan there.
- **Themes.** All colors come from the 10 theme variables (`--bg`, `--deep`,
  `--accent`, `--accent2`, `--tile`), so every new element follows the
  selected theme.

## Build scripts

Setup and building are split into separate scripts:

| Script               | Job                                                        |
|----------------------|------------------------------------------------------------|
| `setup-deps.sh`      | Checks for and installs everything the builds need         |
| `build-linux.sh`     | Builds the AppImage, nothing else                          |
| `build-windows.sh`   | Builds the portable `.exe`, nothing else                   |
| `build-android.sh`   | Builds and signs the `.apk`, nothing else                  |
| `build-all.sh`       | Runs the three build scripts in order, stops at a failure  |

The build scripts don't check anything. If a tool is missing, the build fails
with the tool's own error; run `setup-deps.sh` and try again.

### setup-deps.sh

`./setup-deps.sh [linux] [windows] [android]` (no arguments = all three). It
is safe to re-run: anything already present is skipped.

- **Always:** stops if Rust is missing (install it from rustup.rs), installs
  the Tauri CLI if needed.
- **linux:** the WebKitGTK and build libraries.
- **windows:** `clang`, `lld`, `llvm`, the `x86_64-pc-windows-msvc` Rust
  target and `cargo-xwin`.
- **android:** JDK 21, the Android SDK command-line tools (asks before
  downloading), SDK platform, build-tools, platform-tools and NDK, the Rust
  Android targets, the Tauri Android project (`cargo tauri android init` +
  icons, only if `src-tauri/gen/android/` is missing), and the release
  signing key in `android-keystore/` (only if missing).

System packages are installed with the distro's package manager (asks for
sudo). `distro_family` reads `ID` and `ID_LIKE` from `/etc/os-release` and
returns `arch`, `debian` (includes Ubuntu and derivatives), `fedora` or
`unknown`. `pkg_install <need>...` maps each need to package names with
`pkgs_for`; needs not listed there (`clang`, `lld`, `llvm`, `unzip`) use the
same name everywhere. On an unknown distro it stops and prints the Arch
package names instead. To support another distro, add a case to
`distro_family`, its package names to `pkgs_for`, and its package manager to
`pkg_install`.

### build-common.sh

Sourced by all the scripts above:

- `say` / `fail`: coloured status and error lines.
- `VERSION`: read from `src-tauri/tauri.conf.json`, used in output file names.
- Android settings shared by setup and build: `NDK_VERSION`, `BUILD_TOOLS`,
  `PLATFORM`, `ANDROID_HOME` (default `~/Android/Sdk`), `NDK_HOME`, `KS_DIR`.
- `find_java`: uses `JAVA_HOME` if set, else finds JDK 21 (or 17) under
  `/usr/lib/jvm/java-21-openjdk*`, which matches both the Arch/Fedora folder
  name and Debian's `java-21-openjdk-amd64`.

## Android: local network permission

Android 17 (API 37) blocks apps that target it from connecting to devices on
the local network unless the user grants `ACCESS_LOCAL_NETWORK`. Without it,
the cloud import still works (that's internet traffic) but **Scan network**
finds nothing and the plugs can't be switched.

- `src-tauri/gen/android/app/src/main/AndroidManifest.xml` declares the
  permission.
- `MainActivity.kt` (same folder tree) asks for it on launch, only on
  Android 17+ and only while it isn't granted yet.

If it was denied: Settings → Apps → TheTimeVortex SmartHome → Permissions → Nearby
devices → Allow.

`src-tauri/gen/android/` was created by `cargo tauri android init`, which
`setup-deps.sh` only runs when the folder is missing. Deleting the folder
and running init again loses these edits.

## Automatic network scans

Routers can give a plug a new IP when its DHCP lease renews or it reconnects,
which leaves the saved IP pointing at nothing or at another device. Two
settings (Settings → Network scan) re-run **Scan network** without the user
doing it. That scan matches devices by ID, so it saves each moved plug's new IP.

| Setting | Config key | Default | What it does |
|---|---|---|---|
| Scan the network automatically | `auto_scan` | off | Scans on a timer. |
| Scan every | `auto_scan_interval` (minutes) | 60 | 5, 15, 30, 60, 360, 720 or 1440. Disabled while the toggle is off. |
| Scan when a device can't be reached | `scan_on_failure` | on | After a refresh of all devices, if any device that has a local key is offline, scans once and re-checks only the devices whose IP changed. |

How it runs (all in `ui/app.js`):

- One `scanning` flag covers manual, timed and on-failure scans, so they never
  overlap. A manual scan started during a background one shows a toast.
- Scan-on-failure runs at most once every 5 minutes (`FAIL_SCAN_COOLDOWN`),
  counted from the last scan of any kind, so a plug that's really unplugged
  doesn't cause a scan on every refresh.
- The timer skips a run while the app is hidden or a device request is in
  flight. Timers stop while the app is in the background (Android), so
  coming back to the foreground runs a scan if one was missed.
- Background scans don't show the results list. They show a toast only when
  an IP was updated.

Only refreshes trigger scan-on-failure. A failed on/off tap doesn't, but the
next refresh will.

## App updates

Updates come from the GitHub releases of `REPO` (in `src-tauri/src/lib.rs`).
The code is in `src-tauri/src/updates.rs`, and the UI is on the About tab.
It works like Stream247's updater.

**Channels.** The **Pre-releases** checkbox (`update_prerelease` in the config)
picks one channel:

| Checkbox  | Dropdown lists                         |
|-----------|----------------------------------------|
| Unchecked | Releases only (not marked pre-release) |
| Checked   | Pre-releases only                      |

Drafts are never listed. The dropdown is newest first and marks the newest
and the installed version. Any version in it can be installed: **Install
update**, **Reinstall** (same version) or **Downgrade** (older).

**Version order** (`updates::compare`): the leading `v` is ignored, the numbers
are compared first, and a version without a suffix beats the same version
with one. Suffixes compare piece by piece, letters and numbers separately:
`0.1.0` > `0.1.0-beta1` > `0.1.0-alpha10` > `0.1.0-alpha2`. The running
version is `version` in `src-tauri/Cargo.toml`.

**Release files.** Each release needs one file per platform, matched by its
ending:

| Platform | File       | Install                                                                 |
|----------|------------|-------------------------------------------------------------------------|
| Linux    | `.AppImage` | Replaces the running AppImage (the `APPIMAGE` path) and restarts. Only works when running the AppImage. |
| Windows  | `.exe`     | Renames the running exe to `<exe>.old`, moves the new one in, restarts. The next launch deletes `.old`. |
| Android  | `.apk`     | Saves to the cache folder and opens Android's installer (`ApkInstallerPlugin.kt`). |

If a release has AppImages for more than one CPU, the one naming this CPU
(`x86_64`, `aarch64`) is used.

**Safety checks.** The download address always comes from GitHub's API, and it
must start with `https://github.com/<REPO>/releases/download/`; the page can't
supply its own. The file downloads next to the target (`*.update-part`), and its
first bytes must match the platform (`ELF`, `MZ` or `PK`) before it replaces
anything. A failed download or swap leaves the current app untouched. Progress
is sent to the page as `update-progress` events.

**Android specifics.**
- `REQUEST_INSTALL_PACKAGES` in `AndroidManifest.xml` lets the app open the
  installer. The first time, Android asks the user to allow "Install unknown
  apps" for this app. The app opens that setting, and the user presses Install
  again.
- The apk must be signed with the same keystore as the installed app, or
  Android refuses it.
- Android won't install an apk whose `versionCode` is lower than the
  installed one, so downgrades usually fail there.
- `ApkInstallerPlugin` is created by class name from Rust, so
  `app/proguard-rules.pro` keeps it from being removed by R8 in release builds.

## Sharing devices between installs

**Devices → Share with another device** copies the device list (names, IDs,
local keys, IPs, protocol, switch data point) to TheTimeVortex SmartHome on another phone
or computer. Nothing goes over the network: the data travels as a code.
Settings such as the theme are not shared.

- **Show share code** shows the list as a QR code and as text (`SB1:…`). The
  window closes itself after 60 seconds, because the code contains the local
  keys in readable form.
- **Scan share code** (phones only) opens the camera through
  `tauri-plugin-barcode-scanner`. The scan runs in *windowed* mode: the camera
  is drawn behind the page, which turns transparent (`html.scanning`), so our
  own Cancel button stays on top. The camera permission is requested on the
  first scan.
- **Paste** the text code into the box on any device, then click **Import**.

Importing shows what will change first, then adds new devices and updates
existing ones by device ID. It **never removes** a device. Empty fields in the
code (for example a device with no IP yet) don't overwrite what's already
there, and `auto` doesn't overwrite a detected protocol version.

### Format

`SB1:` + URL-safe base64 (no padding) of `{"devices":[…]}`, using the same
device fields as the config file. `SB1` is a format version: a future format
would use `SB2:` so old codes are never misread. Code: `src-tauri/src/share.rs`
(encode, QR, decode and validate, merge) and the `share_code`,
`preview_share` and `import_share` commands in `lib.rs`.

A QR code holds about 12 devices (around 650 characters for 4). Past that the
QR is left out and only the text code is shown.

### Files

- `src-tauri/Cargo.toml`: `qrcode` (SVG only) and `base64`; the scanner
  plugin is a phone-only dependency.
- `src-tauri/capabilities/mobile.json`: grants `barcode-scanner:default` on
  Android/iOS only.
- `src-tauri/gen/android/app/proguard-mlkit.pro`: keeps the constructors of
  ML Kit's `ComponentRegistrar` classes. ML Kit (the scanner's QR reader)
  creates them by name at startup, so R8 in the release build can't tell
  they're used and removes them. Without the rule, nothing gets registered and
  the app crashes on the first camera frame (`NoSuchMethodException … <init>`
  in logcat, then a `NullPointerException`). The build picks up every `.pro`
  file in `app/`.

## Name and app ID

The app is **TheTimeVortex SmartHome**, with the app ID
`com.thetimevortex.smarthome`. It used to be called Switchboard
(`com.thedoctorttv.switchboard`).

- **Desktop:** the config folder is named after the app ID
  (`~/.config/com.thetimevortex.smarthome` on Linux). On first launch,
  `migrate_old_config` in `lib.rs` copies `config.json` from the old
  `com.thedoctorttv.switchboard` folder next to it, if there is one. The old
  folder is left in place.
- **Android:** a new app ID is a different app to Android, so it installs next
  to the old one instead of updating it, and can't read the old one's data.
  Move the devices over with a share code, then uninstall the old app.
- The Kotlin package folder is
  `src-tauri/gen/android/app/src/main/java/com/thetimevortex/smarthome/`.
- The release signing key's alias is still `switchboard`. It's only a label
  inside `android-keystore/`, and changing it would break signing.
- App icons are generated from `src-tauri/app-icon.png` with
  `cargo tauri icon src-tauri/app-icon.png`; the UI uses a 256 px copy in
  `ui/icon.png`.
