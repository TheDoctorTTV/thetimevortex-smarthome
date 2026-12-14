# TheTimeVortex SmartHome: Docs

## UI layout

One UI (`ui/index.html`, `style.css`, `app.js`) for every platform. Above
720 px the nav (`.nav`) is a left sidebar; at 720 px or less it's a bottom tab
bar and Home tiles go two per row.

- **Pages.** Home, About and (once unlocked) Debug are tabs. Settings has no
  tab: it opens from ⚙ on About, and `PARENT_TAB` keeps About highlighted.
  Any element with `data-goto="<page>"` opens a page. `showPage()` switches.
- **Home** is also the device manager (no separate Devices page). ✎ toggles
  edit mode (tap a tile to edit it, grip to reorder), ↻ refreshes known
  devices, ＋ opens the Add devices sheet (scan, add manually, new group,
  new room). They sit in the banner, which is Home's header (see Rooms).
- **Sheets.** The device editor only closes with Cancel/Save/Remove, so a
  stray click can't throw away typing.
- **Settings** cards are collapsible; which are open is kept in
  `localStorage` (`settings-open`), not the config.
- **Dropdowns.** `enhanceSelect()` draws a themed menu over every `<select>`
  inside `.select-wrap`. The real select stays (invisible) and is the source
  of truth, so the rest of the code uses `.value` and `change` as normal.
- **Icons** are [Tabler Icons](https://github.com/tabler/tabler-icons)
  (outline, MIT, credited at the top of `index.html` and next to the icon
  constants in `app.js`). Each is pasted inline as its inner `<path>`s in a
  `<svg viewBox="0 0 24 24">`, without Tabler's own attributes or the empty
  first path; size, colour and stroke come from `style.css` (stroke width 2,
  round caps and joins, as Tabler draws them). To add one, copy the paths
  from `icons/outline/<name>.svg` in that repo.
- **Themes.** All colors come from `--bg`, `--deep`, `--accent`, `--accent2`,
  `--tile`. Use only these in new elements.
- **Page height.** `body` is `min-height: 100dvh` with `box-sizing:
  border-box`, and `.app` is `flex: 1 0 auto`. Don't give `.app` its own
  `100vh`: on Android the status-bar padding gets added on top and short pages
  scroll.
- **Android bars.** Edge to edge with `SystemBarStyle.dark(TRANSPARENT)`, so
  the bar icons are always light (all themes are dark). A fixed, blurred strip
  (`body::before`) sits under the status bar.
- **Feels like an app, not a web page** (in the app, not demo mode): no
  right-click menu (except text fields), no reload/devtools/zoom keys, no
  Ctrl+wheel or pinch zoom (`zoomHotkeysEnabled: false` plus JS, since Linux
  ignores the setting), no text selection outside inputs and logs, no image
  dragging.

### Animations

All of them are skipped when the user has reduced motion turned on.

- **Nav pill.** One shared pill (`#nav-ind`) slides and stretches between
  tabs (`moveNavIndicator()`). A `ResizeObserver` snaps it back in place when
  sizes change.
- **Page expand.** A `data-goto` button (⚙ on About, ← on Settings) grows a
  circle in its own background color until it fills the window, swaps the
  pages underneath, then fades the circle out (`expandPage()`). The circle
  is a plain `.page-expand` div animated with `transform` and `opacity` only,
  so the compositor does it and the page isn't redrawn each frame. An earlier
  version animated `clip-path` on the whole page, which redraws every frame
  and stuttered on large desktop windows. The new page gets `.no-fade` so it
  doesn't replay its fade-in after the circle is gone (that was a blink at
  the end); the class is dropped once the page is hidden again.
- **Morph pop-ups.** `morphOpen` / `morphClose` grow a modal out of the
  element that opened it (light panel from its tile, release notes from its
  button). A contentless `.morph-ghost` animates between the two boxes and the
  card only fades, because scaling the card would stretch its text. The
  source is passed as a selector, not an element, because Home redraws its
  tiles on every status change.
- **Collapsibles.** `animateDetails()` animates every `details.card`, because
  WebKitGTK can't animate to `height: auto`.

## Debug tab

Hidden until the app icon on About is tapped 7 times (like Android's
developer options). Stored in `localStorage` (`debug-unlocked`). Cards:
Console (the log), Device status (raw `DeviceStatus` JSON), Config (local
keys masked unless ticked), App info (version, config folder, …). These
cards show real names, since they're only on your own screen. **Copy debug
report** copies it all, masked for sending privately (see the masking table
below): names, IDs and paths masked, keys and the cloud Access ID hidden,
local IPs kept.

### Log (Console card)

The log lives in memory (`src-tauri/src/logger.rs`), the newest 3000 lines.
Lines carry only the time, so a `── Wednesday, 2026-12-09 ──` line starts
the log and comes again whenever the day changes.

| Level | What goes there |
|-------|-----------------|
| VERBOSE | Only while **Verbose logging** is on (see below), shown dimmed and italic. Also: firewall detail of the import check, size of a received code. |
| DEBUG | Routine detail, shown dimmed: every device reply with how long it took (`Device 3fa2 (kasa, 10.0.0.53): read OK in 84 ms, on`), page changes, tray clicks, window hidden to the tray, toasts, the executable path, WebKit variables. |
| INFO  | Things the user did or that changed: power and light changes, saved/removed devices and groups, reorders, every changed setting (`Setting close_to_tray: false → true`), tray menu items, links opened, start-with-system entries written or removed, a second launch showing the window, scans, updates, the choice made in every confirm box (`UI: Confirm "Import devices?": Cancel`), "Log cleared". Export & import: code shown (never the code itself), whether this device can receive, the received code's device/group count, the import check result even when nothing is new (`Import check: 0 new, 0 updated, 9 unchanged; groups: 0 new, 0 updated, 3 unchanged, 0 already here`), the import itself, and a timeout or cancel. Startup: version, OS, config folder, how it was started, AppImage path, desktop/session/GDK backend. |
| WARN  | Something failed: device errors, error toasts, a link that couldn't be opened, an import refused or with an unreadable or mistyped code. |
| ERROR | Cloud import failures, JavaScript errors and unhandled promise rejections. |

- **The UI logs too**, through the `log_ui` command (`log()` in app.js).
  Its lines start with `UI:`.
- **Never logged:** local keys and the cloud secret. The cloud Access ID
  only shows as "changed".
- **Masking** happens at two levels (logger.rs):

  | What | Stored, so in **everything** | On screen (Console card) only |
  |---|---|---|
  | Saved device / group name or ID | `Device 3fa2` / `Group 07c1` | |
  | Home folder | `~` | |
  | IPv4 address | kept | `x.x.x.53` (last number kept) |

  What gets **shared** keeps full local IPs, because those reports are meant
  to be sent privately and IPs help with network problems: **Save** (the
  file), **Copy all** and **Copy debug report** (`get_logs` with
  `shared: true`). Device names are never shown in any of them, since people
  often name devices after people.

  - **Stored masking** is done in `logger::push`, so no call site has to
    remember it. The labels are a 16-bit FNV-1a hash of the ID, the same in
    every line and run. `logger::sync()` collects names and IDs on every
    config load and change; whole words only, and names under 2 characters
    are skipped. The list only grows while running, so renamed or removed
    devices stay masked. Lines about a device the config doesn't know yet
    (a Kasa lookup) use `logger::device_label(id)` directly.
  - **IP masking** (`mask_ipv4`) only matches four numbers of 0–255, so
    versions like `131.0.2903.112` are left alone.
  - **Home folder:** `$HOME` / `%USERPROFILE%`, skipped if it's `/` or one
    level deep (Android).
  - **The debug report** also runs its other parts (app info, device status,
    config) through the `mask_text` command, so names, IDs and paths are
    masked there too. Local keys are always `•••` and the cloud Access ID is
    `(hidden)`.

#### Verbose logging

A switch on Debug → Console (`verbose_logging`, off by default). It's
turned off when the Debug tab is hidden, and at launch if the tab isn't
unlocked on this device. `verbose!()` formats nothing while it's off, and
`log_ui` drops the UI's VERBOSE lines.

- **Snapshot**, when switched on and at every launch while on:
  `log_verbose_snapshot()` (lib.rs) logs the app version, the system facts
  from `system.rs`, the WebView version (`tauri::webview_version()`), and
  every saved device (protocol, IP, Tuya version, switch DP, whether a local
  key is set) and group (its members). `logClientInfo()` (app.js) adds only
  what the webview itself knows: window size and scale, language, time zone,
  reduced motion.

  **Hardware and OS come from the system, never the web engine.** Web
  engines hide or fake them so sites can't fingerprint people: WebKitGTK
  reports every GPU as `Apple GPU` and always says `X11` in its user agent,
  and Chromium (WebView2, Android) may start doing the same. `system.rs`:

  | | OS | CPU | GPU | RAM |
  |---|---|---|---|---|
  | Linux | `/etc/os-release`, kernel | `/proc/cpuinfo` | `/sys/class/drm/cardN/device` vendor/device ID and driver, named from `pci.ids` (`/usr/share/hwdata` or `/usr/share/misc`) | `/proc/meminfo` |
  | Windows | Registry `CurrentVersion` (build ≥ 22000 → Windows 11, since `ProductName` still says 10) | Registry `CentralProcessor\0` | Registry display class `{4d36e968-…}\NNNN`: `DriverDesc`, `DriverVersion` | `GlobalMemoryStatusEx` |
  | Android | `getprop` version and API level, kernel | `ro.soc.*` (12+) or `ro.board.platform` | `ro.hardware.egl` (driver family, e.g. `adreno`): no GPU name without a graphics context | `/proc/meminfo` |

  Plus CPU threads everywhere, and the phone's maker and model on Android.
  Never: host or user name, serial numbers, the GPU UUID in
  `/proc/driver/nvidia`, MAC addresses.
- **Every device reply** in full (`DeviceStatus` as JSON: model, kind, light
  capabilities, power, errors).
- **Scans:** which addresses have port 6668 or 9999 open.
- **Save** writes `SmartHome-log-<date>_<time>.txt`, with a header (version,
  OS, time and time zone), to the Downloads folder and opens it in the file
  manager. On Android it goes to the shared `Download` folder
  (`/storage/emulated/0/Download`), since Tauri's `download_dir` there is
  the app's private folder. Android 10 and older can't write there without a
  permission. The error toast then points to Copy all.
- **Opening links** is logged: see [Opening links](#opening-links).

## Device protocols

Every device has a `protocol`: `tuya` (`tuya.rs`, local protocol 3.3–3.5),
`kasa` (`kasa.rs`), or empty. There is **no default**: the user picks one,
or it's set only from proof. Known values are `PROTOCOLS` in both
`config.rs` and `app.js`; a new protocol goes in both.

- **Text, not an enum.** A config or share code from a newer version with an
  unknown protocol would fail to parse as an enum, and `Config::load` would
  rename the whole file to `config.invalid.json`. As text, the device loads
  and its tile says this version can't control it.
- **Flat `Device` struct.** Tuya-only fields (`key`, `version`, `switch_dp`)
  sit beside the shared ones. Nesting would break old configs and `SB1` codes.
- **Old configs** (before 0.3.0) get `tuya` from `Device::infer_protocol` only
  if they have a key, a non-`auto` version or a switch data point.
- **Set from proof:** cloud import (`tuya`), and network scan (Tuya broadcast
  or Kasa reply naming the device's ID). Never over a value the user chose.
- `talk()` in `lib.rs` hands off to `talk_tuya` or `talk_kasa`; both return
  the same `DeviceStatus` (with `model` and `kind`: `bulb`, `strip`, `plug`).

## Kasa devices

Older local protocol, no account or key. JSON scrambled with an autokey XOR
(first key 171). TCP 9999 messages start with a 4-byte big-endian length;
UDP discovery messages don't.

| Request | Used for |
|---|---|
| `system.get_sysinfo` | ID, name, model, state, kind |
| `smartlife.iot.smartbulb.lightingservice.transition_light_state` | Bulbs |
| `smartlife.iot.lightStrip.set_light_state` | Strips (KL400/KL430) |
| `system.set_relay_state` | Plugs |

- **Check the ID before switching.** `talk_kasa` reads `get_sysinfo` first and
  confirms the `deviceId`, because routers reuse IPs and the app must never
  switch the wrong bulb.
- Power strips with `children` aren't supported yet.
- A bulb that's off reports its settings in `dft_on_state`, not `light_state`.
- Newer firmware uses KLAP (HTTP, needs a login) and isn't supported. Tested
  on KL125 firmware 1.1.1.

## Light panel

Tapping a light's tile opens `#light-modal` (`renderLightPanel`).

| Control | Shown when | Sends (`set_light`) |
|---|---|---|
| Auto | Kasa bulbs with adjustable white | `{circadian}` |
| Brightness | `dimmable` | `{brightness}` |
| White temperature | `temp` | `{color_temp}` |
| Color picker | `color` | `{hue, saturation, brightness}`, live |
| Favourites | bulb has presets | that preset |

- **Sliders send once, on release** (`change`, not `input`), so the bulb isn't
  flooded.
- **The color picker sends live** but never has more than one request out:
  only the newest position is kept, at least 120 ms apart. While dragging,
  `renderLightPanel` leaves the picker alone so a late reply can't pull the
  thumb back.
- **Auto** is the bulb's own circadian mode (`mode: "circadian"`), so it works
  with the app closed and needs no open port. Turning it off sends the
  current brightness and temperature so the light doesn't jump. Any manual
  change ends it.
- **Color needs `color_temp: 0`**, or the bulb ignores hue/saturation.
- Bulbs don't report their temperature range; `temp_range` in `kasa.rs` looks
  it up by model (default 2500–6500 K).
- Brightness is at least 1 %, since 0 % looks off while the bulb says on.
- Tuya lights don't have brightness or color yet.

## Groups

A named set of devices with one tile and one light panel. Stored as
`groups: [{ id, name, members }]` (`#[serde(default)]`, so old configs load).
A device can be in several groups and keeps its own tile.

- Commands: `save_group`, `remove_group`. Renaming a device's ID updates its
  groups; removing a device removes it from them, and `tidy_groups` drops
  empty groups.
- **Tile state** comes from the members: "All on", "2 of 3 on", "Offline".
  ⏻ turns all off if any is on, else all on.
- **Group light panel** shows only controls every light supports, and sends
  every change to all of them. No favourites (they're per bulb).
- Share codes carry groups (still `SB1`). Import adds or updates groups by ID
  and never removes one. Each install makes its own group IDs, so a group
  with a new ID is skipped when one here has the same name (ignoring case)
  or the same members (any order); otherwise the same group made on two
  installs would show up twice (`same_set` in `share.rs`).

## Rooms

Rooms organize Home into tabs; unlike groups they don't control anything
together. Stored as `rooms: [{ id, name, members }]` (`#[serde(default)]`);
`members` are group and device IDs, in the room's own tile order.

```
 _______ ___________ _________
| Home  | Living rm | Bedroom |           ← room tabs (only once a room exists),
|       '-----------'---------'---------    the open one runs into the banner
| Home ● 8 of 9 online  (✎)(↻)(+)   [All off][All on] |  ← the banner is Home's header
'------------------------------------------------------'
 [this tab's groups, then devices]
```

- **One room per item.** A device or group is in one room at most.
  `save_room` takes the picked items out of any other room; the room editor
  shows "in Bedroom" next to items that would move. `tidy_rooms` also keeps
  it that way (first room listing an item keeps it).
- **Home tab** shows everything, in the Home order. It's the only view until
  the first room exists; then the tab row appears (`renderRoomTabs`).
- **The banner is Home's header** (Home has no `.section-head`): title and
  Online pill on the left, then edit / refresh / add, and All off / All on
  on the right (a full-width row on phones). It used to show "x/y on",
  Drawing and Refreshed; those are gone. It's one flat colour (`--ban` on
  `.home-head`), shared with the open tab so the two read as one piece.
- **All off / All on** cover the open tab: a room's devices plus its groups'
  members. The Online pill still covers every device.
- **Order is per tab.** Dragging on Home saves `reorder_devices` /
  `reorder_groups`; dragging on a room's tab saves `reorder_room(id, ids)`,
  the room's own order (groups still before devices). A desk lamp can be
  last on Home and first in its room.
- **Tabs** are folder tabs on top of the banner. The open tab is one shared
  element (`#tab-ind`, banner colour, no bottom edge) that slides between
  tabs with the same stretch as the sidebar pill (`slideIndicator`, also
  used by `moveNavIndicator`). Tab backgrounds sit under it, labels
  (`<span>`) above it. The buttons are only redrawn when rooms or names
  change. With many rooms the row scrolls sideways.
- **Swiping** (touch screens, `wireTabSwipe`): a sideways swipe anywhere on
  Home goes to the next (left) or previous (right) tab. Not in edit mode,
  not on the tab row (it scrolls on its own), not from within 24 px of the
  screen's edge (Android's back gesture). It needs 60 px, or a 30 px flick
  under 250 ms, and at least twice as much sideways as vertical movement.
  Past the first or last tab the tiles nudge instead. Touch listeners are
  passive, so scrolling is never held up.
- **Editing a room's tiles** (edit mode on its tab): each tile gets a −
  next to its grip that takes it out of the room (`takeOutOfRoom`; the
  device or group itself stays), and a dashed + square at the end opens the
  room editor in "add" mode: only what isn't in the room yet, no name field,
  picked items go at the end of the room's order.
- **Renaming or removing a room:** in edit mode, tap the open room's tab
  again (tapping another tab just switches). New rooms come from the Add
  sheet → New room. Removing a room keeps its devices and groups. An empty
  room stays until it's removed, with a hint (or just the + in edit mode).
- Commands: `save_room`, `remove_room`, `reorder_room`. Removing a device or
  group, or changing a device's ID, updates the rooms too.
- **The open tab** is remembered in `localStorage` (`home-tab`), not in the
  config, so switching tabs doesn't write the config or log a setting. A
  removed room falls back to Home.
- **Logs** mask room names like groups: `Room 5b20` (`logger::room_label`).

## Animations

All skip themselves when the system asks for reduced motion (`anim()`,
`reduceMotion()`).

| What | How |
|---|---|
| Sidebar pill, open room tab | `slideIndicator`: the leading edge runs ahead, then it settles with a small overshoot |
| Switching room tabs (tap or swipe) | the new tab's tiles slide in from the side that tab is on, staggered (`setHomeTab`); a swipe past the last tab nudges the tiles |
| Edit mode | ✎/✓ turn into each other; grips and − pop in (⏻ when leaving); the + square and hint slide in (`setEditMode`) |
| ↻ refresh | the icon spins while refreshing and finishes its turn before stopping (`spinWhile`) |
| New tiles | tiles that weren't on the open tab at the last draw pop in (added devices, groups, "add to room"); not on first draw or a tab switch (`shownTiles`) |
| − (out of room) | the tile shrinks away, the rest close the gap (`animateTileReorder`) |
| New room | its tab opens up from nothing, then the open tab slides onto it |
| Sheets | the Add sheet grows out of +, editors out of the tile (edit mode), "add to room" out of the + square, the room editor out of its tab; they shrink back on close (`morphOpen` / `morphClose`). Swapping one sheet for another skips the shrink (`closeNow`) |

## Drag to reorder

In edit mode each tile has a grip. Pointer events, not HTML5 drag and drop,
because `draggable` doesn't work with touch in Android's WebView.

- Only the grip has `touch-action: none`, so swiping elsewhere still scrolls.
- Groups and devices are ordered separately. A room's tab has its own order
  (see Rooms).
- `renderHome` skips redraws while dragging, or a status refresh would delete
  the tile under the finger.
- Saved with `reorder_devices(ids)` / `reorder_groups(ids)`. `reorder_by`
  ignores unknown IDs and keeps unlisted items at the end, so a stale list
  can't lose anything.
- Keyboard: arrow keys on a focused grip move the tile.

## Scanning

**Scan network** (`scan_network` in `lib.rs`, `scan.rs`) runs these at once,
about 6 s:

- Listen for Tuya broadcasts on UDP 6666/6667/7000.
- Broadcast Kasa `get_sysinfo` to UDP 9999.
- TCP sweep of each private LAN (up to /22) for ports 6668 and 9999. VPN and
  Docker interfaces are skipped.

The sweep matters: on a Linux PC with ufw, Kasa broadcast replies are dropped
(they come from the bulb's IP, not the broadcast address), so IPs with 9999
open are asked directly (`kasa_identify`). Saved devices are matched by ID and
moved ones get their new IP. Kasa results can be added at once; Tuya ones open
the editor because they still need a local key.

### Automatic scans

Routers can move a device to a new IP. Settings → Network scan:

| Setting | Config key | Default |
|---|---|---|
| Scan automatically (Off, 5 min … 24 h) | `auto_scan_interval` (min, 0 = off) | off |
| Scan when a device can't be reached | `scan_on_failure` | on |

Configs from before 0.3.1-alpha2 had a separate `auto_scan` switch.
`Config::load` reads it once (`skip_serializing`, so it's never written back)
and turns `auto_scan: false` into `auto_scan_interval: 0`.

One `scanning` flag stops scans overlapping. Scan-on-failure runs at most
every 5 minutes, so an unplugged device doesn't trigger a scan per refresh.
Background scans only show a toast when an IP changed.

## Build scripts

| Script | Job |
|---|---|
| `setup-deps.sh [linux] [windows] [android]` | Installs what the builds need (safe to re-run) |
| `build-linux.sh` | AppImage, built wherever it runs (installs missing packages first) |
| `build-windows.sh` / `build-android.sh` | Build one platform, no checks |
| `build-all.sh` | All three, stops at a failure |
| `build-common.sh` | Shared helpers, `VERSION`, Android paths, `find_java` |

`setup-deps.sh` supports Arch, Debian/Ubuntu and Fedora (`distro_family`,
`pkgs_for`, `pkg_install`). To add a distro, add a case to each. For Android
it also runs `cargo tauri android init` and creates the signing key, only if
they're missing.

**AppImage: built where you run it.** `build-linux.sh` builds on whatever
system it runs on: the host, or a distrobox/container if you run it from
inside one. If webkit2gtk-4.1 or the Tauri CLI is missing, it runs
`setup-deps.sh linux` first. An AppImage bundles libraries from the machine
it's built on (and links against its glibc), so it only runs on distros at
least as new as that machine. To support older distros, enter an older
distro's box (e.g. Debian 13, glibc 2.41) and run the script there.

**AppImage: bundled `libgpg-error`.** linuxdeploy bundles `libgcrypt.so.20`
(needed by webkit2gtk and libsecret) but skips `libgpg-error.so.0`, which is
on its exclude list. libgcrypt then pairs with the host's libgpg-error. On a
host with an older one, it fails at startup with
`undefined symbol: gpgrt_add_post_log_func` (seen on Zorin OS 18, which is
based on Ubuntu 24.04 and has libgpg-error 1.47, with the libgcrypt 1.11.0
from a Debian trixie build). `build-linux.sh` finds the build
machine's `libgpg-error.so.0` (its path differs per distro: Debian/Ubuntu
`/usr/lib/x86_64-linux-gnu`, Fedora `/usr/lib64`, Arch `/usr/lib`) and passes
it to `cargo tauri build --config` as `bundle.linux.appimage.files`, which
copies it into the AppImage's `usr/lib`, so the two always match. libgpg-error
is backward compatible, so the newer copy is safe on older hosts.

## Releases

`.github/workflows/release.yml` builds the three files on GitHub and
publishes them. Five jobs; the three builds run at the same time:

```
checks ─┬─► linux    (debian:13 container, build-linux.sh)   ─┐
        ├─► windows  (Ubuntu 22.04 runner, build-windows.sh)  ├─► publish (tags only)
        └─► android  (Ubuntu 22.04 runner, build-android.sh) ─┘
```

A tag push publishes the release; **Run workflow** stops after the builds and
leaves the files as the run's `linux`, `windows` and `android` artifacts.
Only the `android` job gets the signing-key secrets.

**Caches** (Rust builds via `Swatinem/rust-cache`, and in `windows` the
Microsoft CRT/SDK download of cargo-xwin, `XWIN_CACHE_DIR`, key
`xwin-Linux-v1`; bump `v1` to force a fresh download): restored on every run,
**saved only on `main`** (`save-if` / `actions/cache/save` with an `if`).
GitHub only lets a run restore caches saved on its own ref or on the default
branch, so a cache saved by a tag run would only help re-runs of that same
tag, and saving one took about a minute per job. Use **Run workflow** on
`main` now and then to keep the caches warm for releases. (The Microsoft
download alone took 4.5 minutes uncached, and once stalled past 13.)

**Why only Linux is in Debian 13:** the AppImage bundles the build machine's
libraries, so its build machine matters. The `.exe` (Windows SDK from
cargo-xwin) and the `.apk` (Android NDK) don't depend on the build machine's
libraries, and Ubuntu's runner image already has the Android SDK and Java.
A tag push uses the workflow file **in the tagged commit**, so a fix to the
workflow needs a new commit and the tag moved onto it.

**To release:**

1. Set `version` in `src-tauri/Cargo.toml`, and `prerelease` under
   `[package.metadata]` (`true` → pre-release, `false` → latest). It must be
   a TOML boolean, not `"true"`.
2. In `CHANGELOG.md`, rename `[Unreleased]` to `[<version>] - <date>` and add
   a new empty `[Unreleased]` above it.
3. Commit, then `git tag v<version>` and `git push origin v<version>`.

**Checks** (before the build, so a mistake fails in seconds): the tag must be
`v` + the Cargo.toml version; `prerelease` must be `true` or `false`;
`CHANGELOG.md` must have notes under `## [<version>]` (the lines up to the next
`## [` heading become the release body). A manual run only warns about missing
notes.

**Android signing key:** restored from the repository secrets
`ANDROID_KEYSTORE_B64` (`base64 -w0 android-keystore/release.jks`) and
`STOREPASSWORD` (the password only), alias `switchboard`. `keytool -list`
checks them before building. It has to be the same key as local builds, or
Android refuses the APK as an update.

**Why `setup-deps.sh` isn't used in CI:** it prompts (`apt install` without
`-y`, the SDK download question, `sdkmanager --licenses`) and would create a
new signing key. The workflow installs the same packages without prompts, and
takes the Android versions from `build-common.sh`.

**AppImage on Debian 13, on purpose.** The AppImage bundles the build
machine's WebKitGTK and GTK. Built on Ubuntu 22.04 (the first try, for its
older glibc), it exited at once on NVIDIA + KDE Wayland with `Error 71
(Protocol error) dispatching to Wayland display`, while Debian 13 builds work.
Debian 13 is the baseline: the AppImage needs glibc 2.41 or newer. The job runs
in a `debian:13` container and installs Rust itself (the container has none).

## Opening links

Every link (tray menu, About, release notes) goes through `desktop::open_url`
(`open_link` command from app.js; Android uses the opener plugin directly).
Only `http://` and `https://` links are opened.

**AppImage: clean environment.** The AppImage's GTK hook
(`apprun-hooks/linuxdeploy-plugin-gtk.sh`) exports `GTK_PATH`,
`GIO_MODULE_DIR`, `GSETTINGS_SCHEMA_DIR`, `GDK_PIXBUF_MODULE_FILE`,
`GTK_IM_MODULE_FILE`, `GTK_THEME`, `XDG_DATA_DIRS` and more, all pointing at
the AppImage's own Debian files, and `main.rs` sets `GDK_BACKEND` and
`WEBKIT_*`. Child processes inherit all of it. Tested on KDE Wayland with a
Flatpak browser (Zen) that wasn't running: `xdg-open` with that environment
exits 0 and the browser never starts; with the session's environment it
opens. The opener plugin can't change a child's environment, so inside an
AppImage (`APPDIR` set) the app runs `xdg-open` itself after:

- removing `GTK_THEME`, `GDK_BACKEND`, `WEBKIT_DISABLE_DMABUF_RENDERER`,
  `WEBKIT_FORCE_DMABUF_RENDERER`, `APPDIR`, `APPIMAGE`, `ARGV0`, `OWD`,
  `GTK_DATA_PREFIX`;
- in folder lists (`XDG_DATA_DIRS`, `XDG_CONFIG_DIRS`, `PATH`,
  `LD_LIBRARY_PATH`, `GI_TYPELIB_PATH`), dropping only the entries inside the
  AppImage, so Flatpak's export folders stay and the browser's `.desktop`
  file is still found;
- removing any other variable whose value points into the AppImage.

The log says which variables were changed (DEBUG) and warns if `xdg-open`
exits with an error. If `xdg-open` can't be started at all, it falls back to
the opener plugin. Asset Extractor never had this problem: it's egui, so its
AppImage has no GTK hook.

Outside an AppImage (Windows, `cargo tauri dev`) links go to the opener
plugin. It logs "Handed … to the system's browser launcher", which only
means the launcher started without an immediate error.

## Linux display and GPU rendering

`linux_display_setup()` at the start of `main()` sets, before GTK starts:

| Variable | Set to | Why |
|---|---|---|
| `GDK_BACKEND` | `wayland` on Wayland, else `x11` | The AppImage's GTK hook forces `x11` |
| `WEBKIT_DISABLE_DMABUF_RENDERER` | `0` unless set | `1` turns off GPU rendering |
| `WEBKIT_FORCE_DMABUF_RENDERER` | `1` unless set | Skips Debian's NVIDIA patch that copies every frame through the CPU |

Overrides: `WEBKIT_DISABLE_DMABUF_RENDERER=1` (CPU rendering) or
`WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` (older NVIDIA drivers with a blank
window). It's in `main()` because Tauri generates its own `AppRun`.

## Android notes

- **Local network permission.** Android 17 blocks LAN connections without
  `ACCESS_LOCAL_NETWORK`. It's declared in `AndroidManifest.xml` and requested
  in `MainActivity.kt`. If denied: App info → Permissions → Nearby devices.
- `src-tauri/gen/android/` has hand edits (manifest, `MainActivity.kt`,
  ProGuard rules). Deleting it and running init again loses them.
- `proguard-mlkit.pro` keeps ML Kit's `ComponentRegistrar` constructors;
  without it the release build crashes on the first QR camera frame.
- **APK version: written by `build-android.sh`.** Gradle takes the APK's
  `versionName`/`versionCode` from `gen/android/app/tauri.properties`
  (gitignored). The Tauri CLI only writes that file from `version` in
  `tauri.conf.json`, which this project leaves out (Cargo.toml is the one
  version), so `build-android.sh` writes it before every build:
  `versionName` = the Cargo.toml version, `versionCode` = major × 1,000,000 +
  minor × 1,000 + patch (Tauri's formula; `0.3.1-alpha2` → 3001).
  Pre-releases of one version share a code, which Android accepts as an
  update; a lower code is refused as a downgrade ("App not installed").
  Before this, the CI build came out as `1.0` / 1, and local builds kept a
  stale `0.3.0-alpha1` / 3000 from when `tauri.conf.json` still had a version.
  This is only Android's package version (App info). The app's own version
  (About, update checks) is `CARGO_PKG_VERSION` in Rust.

## System tray (Windows and Linux)

`src-tauri/src/desktop.rs`. Left click toggles the window; the right-click
menu has Show, Check for updates, website, GitHub, Quit.

- **Linux uses `ksni`**, not Tauri's tray, because libappindicator never
  reports left clicks. No tray host means no icon.
- **Windows uses Tauri's tray** through the `windows-tray` feature, which
  `build-windows.sh` passes. It isn't under `[target.'cfg(windows)']` because
  the Tauri CLI would then see `tray-icon` in Linux builds too and fail the
  AppImage.
- **One running copy** via `tauri-plugin-single-instance` (D-Bus / named
  mutex, no ports). Update restarts use `app.restart()` from a thread so the
  lock is released first.
- **Settings → General:** Start with the system, Start minimized, Close to
  tray (all off by default). Without a tray icon the last two are ignored so
  the window can't get stuck hidden. The window starts `"visible": false` to
  avoid a flash.

## App updates

From the GitHub releases of `REPO` (`lib.rs`), code in `updates.rs`, UI on
About. **Settings → General → Pre-release updates** (`update_prerelease`)
switches between releases only and pre-releases only. Updates are always
checked on launch (quietly: the pill on About only changes; there's no
setting for it). Nothing ever installs on its own: the user presses the
button.

- **Update dialog on launch** (`promptUpdate()` in `app.js`). When the launch
  check finds a newer version that can be installed here, a dialog shows its
  release notes with **Skip** and **Update**, instead of the "is available"
  toast. Skip (or a click outside) saves that version in `update_skipped`:
  later launches don't open the dialog or show the toast for it (the pill
  and the Update button on About still offer it), but the next newer version opens
  it again. Update counts as the confirmation: it goes to About (where the
  download progress is) and installs without a second confirm box. Never
  shown for a downgrade, or when the install is blocked (then the toast and
  the note on About explain it). Manual checks never open it.

- **One button, no version picker.** Older versions can be buggy, so the app
  never offers them. About has Release notes plus one update button
  (`renderUpdateButton()` in `app.js`), which only ever targets the newest
  version of the channel:

  | Newest vs. running | Desktop           | Android           |
  |--------------------|-------------------|-------------------|
  | newer              | Update            | Update            |
  | same               | Check for updates | Check for updates |
  | older              | Downgrade         | Check for updates |

  "Older" means the running build isn't in the channel (a dev build or the
  other channel). Android refuses to downgrade without uninstalling first.
  There's no reinstall, as in most apps. If the update can't be installed on
  this build (e.g. not run from an AppImage, or no file for this platform),
  the button stays on "Check for updates" and a note under it says why.
- **GitHub** is the small mark next to the version pill (opens the repo).
- **Versions** are compared numerically; a version without a suffix beats the
  same with one. The version lives only in `Cargo.toml`: `tauri.conf.json`
  has no `version`, so Tauri uses Cargo's.
- **Release files:** `.AppImage` (replaces `$APPIMAGE`), `.exe` (running exe
  renamed to `.old`, deleted next launch), `.apk` (opens Android's installer).
- **Safety:** the URL must start with
  `https://github.com/<REPO>/releases/download/`, and the file's first bytes
  must match (`ELF`, `MZ`, `PK`) before anything is replaced.
- **Release notes** render Markdown from the release `body`, with all text
  escaped first so a release can't inject HTML.
- **Android:** needs "Install unknown apps", the same signing key, and won't
  downgrade `versionCode`.

## Sharing devices between installs

Settings → Export & import copies devices, groups and rooms (not settings). Code:
`transfer.rs`, `share.rs`.

```
Export (PC)                                  Import (phone)
shows "042 917" + QR (SBX1:042917)           scan or type the code
                                             listen on TCP 47820–47824
connects out to the LAN + Tailscale peers ─▶
SPAKE2 with the code ◀──────────────────────▶ same 32-byte key
AES-256-GCM device list ────────────────────▶ preview → Import
"Sent ✓" ◀──────────────────── encrypted "ok"
```

- **The QR holds only the code**, so it stays small. A whole device list made
  QRs too dense for a camera.
- **The importer listens, the exporter connects out**, so any PC can export
  without opening ports. Ports are fixed so a typed code still works.
- **6 digits are safe** because the code isn't the key: SPAKE2 gives one guess
  per attempt and a recording can't be brute-forced. Import stops at the first
  wrong code; Export gives up after 3.
- **Linux firewall.** Before listening, `listen_check` detects ufw or
  firewalld without root. If blocked, the user can open the ports for this
  import only (one `pkexec` prompt; a root script closes them afterwards even
  if the app crashes), use a text code, or copy a permanent rule (not
  recommended).
- **Text code fallback:** `SB1:` + base64 of `{"devices":[…],"groups":[…],"rooms":[…]}`.
  Contains local keys in readable form. A new format would be `SB2:`; new
  optional fields don't need one.
- **Import never removes** devices or groups, and empty fields don't
  overwrite existing ones. It never reorders either: what's already here
  keeps its place on Home, new devices and groups go at the end. Groups that
  are already here under another ID are skipped (see Groups).
- **Rooms import the same way** (by ID, else skipped if the name or members
  match), but where things are here wins: an item already in a room here
  stays put, so an incoming room only takes items not in a room yet, and is
  skipped if that leaves it empty. A room that lists a skipped group gets
  the matching group here instead. Older versions ignore `rooms` in a code.

## Name and app ID

**TheTimeVortex SmartHome**, `com.thetimevortex.smarthome`. Formerly
Switchboard (`com.thedoctorttv.switchboard`).

- Desktop: `migrate_old_config` copies the old `config.json` on first launch.
- Android treats the new ID as a different app; move devices with a text code.
- The signing key's alias is still `switchboard`; changing it breaks signing.
- Icons: `cargo tauri icon src-tauri/app-icon.png`; the UI uses `ui/icon.png`.
