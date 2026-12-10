# TheTimeVortex SmartHome: Docs

## UI layout

The UI (`ui/index.html`, `ui/style.css`, `ui/app.js`) uses one layout for
every platform. CSS rearranges it based on the screen width:

| Width        | Navigation                         | Home tiles     |
|--------------|------------------------------------|----------------|
| > 720 px     | Sidebar on the left (`.nav`)       | Auto-fill grid |
| ≤ 720 px     | Bottom tab bar (same `.nav` element) | 2 per row    |

- **Navigation.** `.nav` holds the brand and the `.nav-item` tabs: Home,
  About and, once unlocked, Debug (see [Debug tab](#debug-tab)). On desktop it's a sticky sidebar, and the active item is
  an accent pill. On mobile it's fixed to the bottom, and the active item's
  icon sits in a small accent pill. The brand is hidden on mobile. The
  mobile bar uses the same frosted glass as the [status bar
  scrim](#ui-layout) (`--bg` at 65 % plus `backdrop-filter: blur(12px)`), so
  content scrolling under it is blurred. The background has to stay
  see-through: on a solid color the blur has nothing to show.
- **Nav pill animation.** The active tab has no background of its own. One
  shared pill, `#nav-ind` (`.nav-ind`, first child of `.tabs`), sits behind
  the tabs. `moveNavIndicator()` in `app.js` sizes it to the active tab on
  desktop, or to the tab's `.ni-icon` on mobile. When the tab changes, it
  animates `left/top/width/height` with the Web Animations API in 480 ms. At
  the 42 % keyframe the edge facing the new tab has already gone 85 % of the
  way and the back edge only 30 %, so the pill stretches toward the new tab
  and thins slightly. It then catches up with a small overshoot
  (`cubic-bezier(.3,1.35,.55,1)`), and the new tab's icon bounces (`.pop`).
  The animation starts from the pill's current box, so tapping again while
  it's still moving doesn't make it jump. A `ResizeObserver` on `.tabs` and
  every tab puts the pill back in place, without animating, when sizes
  change. That covers start-up, resizing the window, switching between
  sidebar and bottom bar, and the Debug tab appearing. If the user has
  reduced motion turned on (`prefers-reduced-motion`), the pill jumps
  instead of animating. Opening Settings from About doesn't move it,
  because About stays the active tab.
  `showPage()` in `app.js` switches pages.
- **Pages without a tab.** Settings has no tab. It opens from the ⚙ button in
  About's top-right corner, and its ← button goes back. `PARENT_TAB` in
  `app.js` maps it to `about`, so the About tab stays highlighted while
  Settings is open. Any element with `data-goto="<page>"` opens that page.
- **Page expand animation.** A `data-goto` button passes itself to
  `showPage(name, from)`, and `expandPage()` grows the new page out of it as
  a circle (`clip-path: circle()`, 560 ms) over the old page. The old page
  sinks to 97 % and dims while it's covered. So ⚙ expands into Settings,
  and Settings' ← expands into About. Tab taps don't pass a button and keep
  the plain fade.
  - The old page has to stay visible underneath, so while the animation
    runs the new page is `.expanding`: `position: fixed` exactly over
    `<main>`, with the same box and padding (its content is already where
    it will end up) and the theme background. The old page is `.leaving`
    (kept displayed).
  - At the end both go back to normal flow and nothing moves. z-index 5
    keeps it under the mobile tab bar.
  - The button is measured at the start of `showPage`, because once its
    page is hidden it has no box.
  - The circle uses `clip-path`, which only hides parts of the page and
    never stretches it, so text stays sharp the whole way.
  - Picking another page mid-animation ends the running one first
    (`endPageExpand`). If the user has reduced motion turned on, the page
    switches instantly.
- **Page layout.** Every page starts with a `.section-head`, a 3-column grid:
  `.head-start` (top-left), the title and any status pill centered in
  `.title`, and `.head-end` (top-right). Everything below goes in a `.body`
  column (max 880 px), centered. About has only the ⚙ in `.head-end`, no title.
- **Header icon buttons** (`.icon-btn`: ✎, ↻, ＋, ⚙, ←) are filled with the
  accent mixed 32 % into `--tile`, with a faint white ring (an inset
  `box-shadow`, so the size doesn't change). Plain `--tile` was almost the
  same color as `--bg` and the buttons disappeared. While active (✎ in edit
  mode) they're full `--accent`.
- **Home.** Home is also where devices are managed. There is no separate
  Devices page, because it showed the same list.
  - Header: ✎ edit mode (top left), the title with the online pill, then
    ↻ refresh and ＋ add (top right). ↻ only asks known devices for their
    state (about 1 s). ＋ opens the **Add devices** sheet: Scan network
    (about 10 s, finds IPs) and Add manually. Scan results show in that
    sheet. An unknown device's **Add** button opens the editor with its IP
    filled in.
  - The **banner** above the tiles shows how many devices are on, the power
    draw and the last refresh, tinted with the theme accent. Reachability is
    shown by the online pill.
  - Each device gets a tile with a badge (top left: an outlet, or a bulb for
    lights), a power button (top right), and the name and state at the
    bottom. A light that's on tints its badge with its current color and shows
    its brightness ("On · 70 %"). Tapping a light's tile (anywhere but ⏻)
    opens the [light panel](#light-panel). Tiles are a fixed
    200 px wide (`justify-content: center`), so a few devices sit in the middle
    instead of filling the left side. On mobile, tiles are two per row at full
    width.
  - **Edit mode** (✎, which turns into ✓ while on): tiles get a dashed
    outline, the power button is replaced by a grip to
    [drag to reorder](#drag-to-reorder), and tapping a tile opens the
    **device editor** sheet (edit or remove). A
    tile also says what's still missing ("Needs local key and IP address").
    All off / All on are hidden while editing. Leaving Home ends edit mode.
  - **All off / All on** sit centered below the grid and are hidden when
    there are no devices.
- **Sheets.** The Add devices sheet and the device editor are `.modal`
  pop-ups (`.modal-card.sheet`, up to 560 px wide). Clicking outside closes
  the Add devices sheet, unless a scan is running. The editor only closes with
  Cancel, Save or Remove, so a stray click can't throw away typing.
- **Settings.** Each section is a collapsible `<details class="card">`:
  Theme, General, Network scan, Export & import, and Import from Tuya cloud.
  The collapsed header shows the current value where it helps (theme name,
  scan interval). Which cards are open is kept in `localStorage`
  (`settings-open`). It's specific to each install and isn't saved to the
  config file. After a cloud import, the app switches to Home, opens the Add
  devices sheet and runs a scan there.
- **Collapsible animation.** Every `details.card` (Settings, Debug) and
  `details.help` slides open and shut. `animateDetails()` in `app.js` takes
  over the summary click, because a `<details>` toggles instantly and CSS
  can't animate to `height: auto` in WebKitGTK.
  - Opening sets `open` first, then animates the element's height from closed
    to full.
  - Closing animates down to the summary's height and only clears `open` at
    the end. The `.closing` class turns the arrow back right away.
  - The content fades and slides 6 px as it goes.
  - The duration grows with the height change, from 240 to 460 ms.
  - Clicking mid-animation reverses from the current height.
  - If the user has reduced motion turned on, the normal instant toggle is
    left alone.
  - The `toggle` event still fires, so remembering which cards are open
    (`settings-open`) works as before.
- **Dropdowns.** No dropdown uses the system's own style. `enhanceSelect()`
  in `app.js` gives every `<select>` inside a `.select-wrap` a themed
  `.dd-btn` and a `.dd-menu` pop-up. The menu is frosted, the picked option
  sits in an accent pill with a ✓, and the ▾ turns over while it's open.
  - **The real select is the source of truth.** It stays in the page,
    invisible (`opacity: 0`, no pointer events, `tabindex=-1`). The rest of
    the app still sets `.value`, fills it with `innerHTML` and listens for
    `change`, with no changes needed.
  - **Keeping the button's text in step.** That select's own
    `value`/`selectedIndex` setters are wrapped to refresh it, and a
    `MutationObserver` catches new options and `disabled`. A new `<select>`
    only needs to be inside a `.select-wrap` to get the same treatment.
  - **Picking an option** sets `option.selected` and fires `input` and
    `change`, like the system dropdown. Disabled options (like the editor's
    "Choose…") aren't listed, and show greyed in the button while selected.
  - **The menu** is rebuilt from the options each time it opens, so lists
    filled later (protocols, versions) are always current. It's added to
    `<body>` with `position: fixed` and z-index 30, so a scrolling sheet
    can't clip it and it shows above modals. It opens below the button, or
    above if there's more room there.
  - **Animation.** The menu unfolds from the button's edge
    (`clip-path: inset()`, 240 ms) and fades out in 130 ms. With reduced
    motion turned on it simply appears and disappears.
  - **Closing and keys.** ↓/↑ open it and move, Home/End jump, Enter/Space
    pick, Esc closes, and Tab closes and moves on. Tapping outside,
    scrolling the page or resizing closes it.
  - The select stays focusable so the editor's required **Protocol** can
    still show the browser's "please select" message.
- **Themes.** All colors come from the 10 theme variables (`--bg`, `--deep`,
  `--accent`, `--accent2`, `--tile`), so every new element follows the
  selected theme.
- **Page height.** `body` is exactly one screen tall (`min-height: 100dvh`,
  with its safe-area padding counted inside thanks to `box-sizing:
  border-box`), and `.app` fills the rest (`flex: 1 0 auto`). Don't give
  `.app` its own `100vh`: on Android the body's top padding (the status bar
  inset) is added on top, and short pages like About can then scroll by that
  amount.
- **Android system bars.** The app draws edge to edge (`enableEdgeToEdge` in
  `MainActivity.kt`) with `SystemBarStyle.dark(TRANSPARENT)` for both the
  status and navigation bars, so their icons are always light. The default
  (`auto`) follows the phone's light/dark mode, which gave dark icons on the
  app's dark background when the phone was in light mode. All 10 themes are
  dark, so light icons always fit.
- **Status bar scrim.** `body::before` in `style.css` is a fixed strip as
  tall as the status bar (`env(safe-area-inset-top)`): the theme's `--bg` at
  65 %, `backdrop-filter: blur(12px)` and a soft shadow at its bottom edge.
  Content scrolling under the clock and icons is blurred and darkened
  instead of overlapping them. `--sb` is 1px when there's a status bar inset
  and 0 when there isn't, and the shadow is scaled by it, so on desktop (no
  inset) the strip is 0 px tall with no shadow line. z-index 15: above the
  tab bar (10), under modals (20). Hidden while the QR scanner is open.
- **No right-click menu.** In the app, `app.js` cancels the `contextmenu`
  event, so the webview's own menu (Back, Reload, Inspect…) never opens.
  Text fields (`input`, `textarea`, `[contenteditable]`) are exempt so
  Cut/Copy/Paste still work. Demo mode in a normal browser isn't affected.
  On Android a long-press on a text field still shows the system text menu.
- **No reload or devtools shortcuts.** A capture-phase `keydown` listener in
  `app.js` cancels F5, Ctrl/⌘+R (and +Shift), F12, Ctrl+Shift+I/J/C,
  ⌘+⌥+I/J/C, Ctrl/⌘+U and the zoom keys Ctrl/⌘ + `+` `=` `-` `_` `0`, so
  the page can't be reloaded, inspected or zoomed from the keyboard. Only in the app, not demo mode. Normal editing keys
  (Ctrl+C/V/X/A/Z) are untouched.
- **No zoom.** `"zoomHotkeysEnabled": false` on the window in
  `tauri.conf.json` (also Tauri's default, written out so it stays off). On
  Windows it turns off WebView2's zoom control: Ctrl+scroll, Ctrl +/- and
  pinch. On Linux it only means Tauri adds no zoom keys of its own. So
  `app.js` also cancels the zoom keys (above) and `wheel` events with Ctrl/⌘
  held (a touchpad pinch sends these too). That listener is
  `passive: false`, because browsers ignore `preventDefault()` on passive
  wheel listeners. Only in the app, not demo mode.
  On touch screens (Android), the viewport tag in `index.html` has
  `maximum-scale=1, user-scalable=no`, so a two-finger pinch can't zoom. As a
  backup, `html { touch-action: pan-x pan-y }` in `style.css` lets touch
  scroll but not pinch- or double-tap-zoom. These two apply in demo mode too.
- **No text selection.** `style.css` sets `user-select: none` on `body`
  and turns it back on for `input`, `textarea` and `[contenteditable]`, so
  dragging or double-clicking doesn't highlight labels and buttons. The
  Console log (`.console`), Debug dumps (`.dump`) and the firewall commands
  (`.fw-row code`) stay selectable through their own rules. This applies in
  demo mode too.
- **No image dragging.** `img, svg { -webkit-user-drag: none }` in
  `style.css` stops images (the app icon, tile icons) from being dragged out
  as a ghost image or dropped as a file. A `dragstart` listener in `app.js`
  cancels drags that start on an image, for webviews that ignore that
  property. The app has no drag-and-drop of its own (reordering uses ‹ ›).

## Debug tab

The log console lives on a hidden **Debug** tab. It works like Android's
developer options: tap the app icon on About 7 times. From the 3rd tap a
toast counts down ("You are 4 taps away from debug mode"). Taps more than
3 s apart start the count over. After unlocking, the tab sits after About in
the menu.

- The unlock is stored in `localStorage` (`debug-unlocked`), so it's per
  install and isn't in the config file or share codes. **Hide debug tab** at
  the bottom of the page removes it again.
- The page is collapsible cards like Settings. Everything refreshes every
  1.5 s while the page is open (`renderConsole` + `renderDebug`), and a dump
  is only rewritten when its text changed, so scrolling and selecting survive.

| Card | Shows |
|---|---|
| Console | The log (same as the old Console tab), with Clear and Copy all |
| Device status | The last `DeviceStatus` from the backend for each device, as JSON. Refresh all and Scan network buttons (the scan prints its details to the log). |
| Config | `config.json` as the app holds it. Local keys are masked unless **Show local keys** is ticked. |
| App | Version, platform, config folder, device count, last refresh and scan, whether a scan or requests are running, window size |

**Copy debug report** copies all of the above (app info, device status,
config and the whole log) as one text block for bug reports. Local keys are
always masked in it, even when Show local keys is ticked. Nothing else is
redacted: IPs and device IDs only mean something on your own network.

## Device protocols

Every device has a `protocol` field that says how the app talks to it. The
app isn't tied to one brand, so there is **no default protocol**: a new
device starts with none, and the user picks one in the editor.

| Value | Talks to | Code |
|---|---|---|
| `tuya` | Tuya / Smart Life devices, local protocol 3.3 to 3.5 | `tuya.rs` |
| `kasa` | TP-Link Kasa devices on the older local protocol (TCP 9999) | `kasa.rs` |
| empty | Nothing yet. The tile says "Choose this device's protocol". | |

The known values are `PROTOCOLS` in `src-tauri/src/config.rs`, and the
UI has a matching `PROTOCOLS` list (value and label) in `ui/app.js`. A new
protocol has to be added to both.

**Config shape.** `Device` stays one flat struct: `id`, `name`, `protocol`
and `ip` are shared, and `key`, `version` and `switch_dp` are Tuya-only
(left empty for others). Nesting the per-protocol settings would have broken
existing config files and `SB1` share codes.

**Why text and not an enum.** `protocol` is a `String`, checked against
`PROTOCOLS` when a device is saved. With a Rust enum, a config or share code
from a newer version containing a protocol this version doesn't know would
fail to parse. `Config::load` then renames the whole file to
`config.invalid.json` and starts empty. As text, such a device loads, its
tile says "This version can't control … devices yet", and the editor keeps
the value.

**Filling it in for old configs.** Configs and share codes from before
0.3.0 have no `protocol`. `Device::infer_protocol` fills it in only when the
other fields prove it. A local key, a protocol version other than `auto`,
or a switch data point only exist for Tuya, so any of them means `tuya`. A
device with none of these stays empty for the user to choose. `Config::load`
runs this on every device and saves the file once if anything changed.

Other places that set it, but only from proof and never over a value the user
chose:
- **Tuya cloud import:** adds devices as `tuya`, and sets `tuya` on matching
  devices with an empty protocol.
- **Network scan:** a Tuya discovery broadcast naming a device's ID sets
  `tuya` if it was empty, and a Kasa reply with a device's ID sets `kasa`.
  Only `tuya` devices take part in matching keys to unknown IPs.
- **Scan results:** each result says which protocol answered, so **Add**
  saves Kasa devices as `kasa` and opens the editor with `tuya` picked for
  Tuya ones. See [Scanning](#scanning).

`talk()` in `lib.rs` checks the protocol and hands off to `talk_tuya` or
`talk_kasa`. Both return the same `DeviceStatus`, so the UI doesn't care
which protocol answered. `DeviceStatus` also has `model` (Kasa's model name,
shown on the tile) and `kind` (`bulb`, `strip` or `plug`; bulbs and strips get
a bulb icon instead of the outlet).

**Editor.** The Protocol dropdown comes first. "Choose…" is only listed while
nothing is chosen. Fields with `data-only="<protocol>"` show only for that
protocol, so Local key, Tuya version and Switch data point appear once Tuya is
picked. `save_device` refuses an empty or unknown protocol.

## Kasa devices

`src-tauri/src/kasa.rs` talks to TP-Link Kasa devices over their older
local protocol. No TP-Link account or key is needed.

**Wire format.** JSON, scrambled with an autokey XOR cipher (first key 171).
Encrypting carries each *output* byte forward as the next key, decrypting
carries each *input* byte. Over TCP (port 9999) every message starts with a
4-byte big-endian length; over UDP (discovery) it doesn't. The app opens one
TCP connection per request, with a 5 s timeout.

| Request | Used for |
|---|---|
| `{"system":{"get_sysinfo":{}}}` | ID (`deviceId`), name (`alias`), model, on/off |
| `smartlife.iot.smartbulb.lightingservice` → `transition_light_state {on_off, transition_period: 0}` | Switching bulbs (KL/LB series) |
| `smartlife.iot.lightStrip` → `set_light_state {on_off, transition: 0}` | Switching light strips (KL400/KL430) |
| `system` → `set_relay_state {state}` | Switching plugs and switches |

The kind is read from `get_sysinfo`: `light_state` means a bulb, plus
`length` means a strip, and `relay_state` means a plug. A reply with
`children` is a power strip with several outlets, which would need each
outlet addressed separately. It isn't supported yet and shows an error.

**Switching.** `talk_kasa` reads `get_sysinfo` first and checks that its
`deviceId` is the device the user tapped. Routers hand out IPs again, so the
same address can later belong to another bulb, and the app must never switch
the wrong one. It then sends the on/off request and reads `get_sysinfo`
again for the real state.

**Adding one.** In the editor, pick Kasa, type the IP and press **Look up by
IP** (`kasa_lookup`). It fills in the device ID and, if empty, the name from
the Kasa app. Usually easier: ＋ → **Scan network**, then **Add** or **Add
all** (see [Scanning](#scanning)).

**Gotchas.**
- A bulb that's off reports only `on_off: 0` in `light_state`; its
  brightness and color are in `dft_on_state` instead. `parse_light` reads
  whichever is there, so the panel shows the setting the bulb comes back on
  with.
- Kasa devices on newer firmware use an encrypted protocol (KLAP, HTTP on
  port 80) that needs the TP-Link login. Those don't answer on 9999 and
  aren't supported.
- The tested bulbs (KL125(US), firmware 1.1.1) answer the old protocol
  without any login.

## Morph pop-ups

`morphOpen(modal, selector)` and `morphClose(modal)` in `app.js` make a
`.modal` grow out of whatever opened it, and shrink back into it. The light
panel uses them with its tile, and the release notes dialog with the
**Release notes** button (`#btn-releases`). A source's corner radius is
clamped to half its height before animating, so a pill button's 999px
radius rounds off smoothly into the card's 16px instead of staying a pill
until the last few frames.

```
open:  tile box ──ghost grows (440 ms)──▶ card box     card fades in over the 2nd half
close: card box ──ghost shrinks (360 ms)─▶ tile box    card fades out in the 1st third
```

- **Ghost, not the card.** Scaling the card would stretch its text and
  squash its corners. Instead, a contentless `.morph-ghost` animates its
  `left/top/width/height`, corner radius and background from the source's
  box to the card's box. The real card never moves, it only fades. The
  card fades in from 50 % of the open, when the ghost is within a few px of
  it. Starting earlier shows two boxes at once.
- **Source as a selector.** Home redraws its tiles (`innerHTML`) on every
  status change, so a stored element can be gone by the time the panel
  closes. The selector is looked up again on close. While the pop-up is
  open, the source is hidden by a `<style id="morph-hide">` rule, which
  also survives redraws, so it looks lifted out of the page.
- **Fallbacks.** If the source is missing or off screen, the card just
  fades and scales in place. If the user has reduced motion turned on,
  the pop-up shows and hides with no animation.
- **Fast taps.** A new open or close cancels a running morph first
  (`stopMorph`), so open→close→open never leaves a ghost or a hidden tile
  behind.
- The backdrop's dimming fades in and out with it.

## Groups

A group is a named set of devices controlled together: one tile on Home,
and one light panel for all its lights. It's mostly for lights, but any
device can be a member (a group's ⏻ switches plugs too), and a device can
be in several groups. Members still have their own tiles.

**Stored** in `config.json` as `groups: [{ id, name, members: [device id…] }]`
(`Group` in `config.rs`). The field came later: `#[serde(default)]` on
`Config` means older configs load with no groups. The ID is made by the
backend (`g` + 8 hex digits) and never shown.

**Commands** (`lib.rs`):
- `save_group` creates a group (empty `id`) or changes one. It trims the
  name (required), drops members that aren't saved devices and duplicates,
  and needs at least one member left.
- `remove_group` removes the group. Its devices stay.
- `save_device` with a changed ID changes it in every group too, so the
  device stays in its groups.
- `remove_device` takes the device out of its groups, and
  `Config::tidy_groups` drops any group left with no members.

**Home.** Group tiles (`groupTile` in `app.js`) come before the device
tiles. A second card peeks out behind each one so it reads as "several". A
group has no status of its own, so the tile works it out from its members:
- **State:** "All on", "2 of 3 on" or "All off", "Offline" when no member
  answers, plus the brightness of the first member that's lit. The badge is
  tinted with that member's color.
- **⏻:** turns everything off if any member is on, otherwise turns
  everything on (`setGroupPower`), with all requests sent at once.
- **Tap:** opens the light panel for the group (`openGroupLight`), if at
  least one member is a light that has answered. A group of plugs only has
  its ⏻.
- **Edit mode:** tapping the tile opens the group editor. Its grip drags it
  among the other groups ([Drag to reorder](#drag-to-reorder)).

**Group editor** (`#group-modal`): opened from **New group** in the ＋
sheet, or by tapping a group tile in edit mode. It has a name and a
checklist of saved devices, lights first. Remove asks first and leaves the
devices alone.

**Light panel for a group.** The panel works on `panelIds()`: one light, or
the group's members. `panelState()` merges what it shows over the members
that are lights:
- The setting shown is the first member that's on, or else the first one.
- A control only appears if every light has it (dimmable, color,
  temperature), and the temperature range is the part all of them support.
- Favourites are per bulb, so a group has none.
- The panel's ⏻ follows the group's ⏻ rule.
- Every change goes to all the lights at once (`panelSetLight`). The color
  picker's live sending (`setLightLive`) also sends to all of them, and
  waits for every reply before sending the next position.

**Sharing.** Share codes and Export carry groups (`Payload.groups` in
`share.rs`, `#[serde(default)]`), still as `SB1`:
- Older codes without groups still import.
- Older versions reading a newer code just ignore the field.
- Importing adds new groups and replaces the name and members of known ones
  (matched by ID). It never removes a group. Members that don't exist after
  the import are dropped by `tidy_groups`.
- The import preview and toast also count groups.

## Drag to reorder

In edit mode every tile has a grip (`.drag-handle`) in its corner instead
of ⏻. It's modelled on the link editor of the TheTimeVortex website
(`pages/creators/edit.html`). Code: the "drag to reorder" section of
`app.js`.

```
press the grip ─▶ ghost: a copy of the tile follows the finger (keeps the
                  grab offset, lifted to 105 % with a big shadow)
                  hole: the tile itself stays in the grid, empty and dashed
move ──────────▶ the tile under the finger decides where the hole goes:
                  near its middle height its left/right half decides,
                  otherwise above/below (works for a grid). The other
                  tiles slide to their new places (FLIP, 240 ms).
                  Within 70 px of the top or bottom (on phones: of the tab
                  bar) the page scrolls, faster closer to the edge.
release ───────▶ the ghost glides into the hole (220 ms), then one
                  reorder_devices / reorder_groups call saves the order
Esc ───────────▶ all tiles slide back, nothing is saved
```

- **Only the grip takes the finger.** It has `touch-action: none`, so
  dragging it doesn't scroll, while swiping anywhere else on a tile still
  scrolls the page. That matters on a phone, where the grid fills the
  screen in edit mode.
- **Not the browser's drag and drop.** HTML5 `draggable` doesn't work with
  touch in Android's WebView, so it uses pointer events, which work for
  mouse and touch alike.
- **Groups and devices are sorted separately.** Group tiles stay before the
  device tiles, and a tile only trades places with tiles of its own kind.
  Dropping a group past the last group leaves it last among the groups.
- **Home doesn't redraw mid-drag.** `renderHome` skips rebuilding the grid
  while `dragging` is set, otherwise a status refresh would throw away the
  tile under the finger. The drop renders everything again.
- **Saving.** `reorder_devices(ids)` / `reorder_groups(ids)` (`lib.rs`) take
  the whole new order. `config::reorder_by` sorts by it: IDs it doesn't
  know are ignored, and items not in the list keep their order at the end,
  so a stale list can't lose or duplicate anything. It replaced
  `move_device`.
- **Keyboard.** On a focused grip, ←/↑ move the tile one place earlier and
  →/↓ one place later, with the same slide. It's saved straight away and
  the grip keeps focus.
- If the user has reduced motion turned on, nothing slides or glides.

## Light panel

Lights (Kasa bulbs and strips so far) report a `light` object in their
`DeviceStatus`, and tapping their tile opens a panel (`#light-modal`,
`renderLightPanel` in `app.js`). The panel grows out of the tile and shrinks
back into it (see [Morph pop-ups](#morph-pop-ups)):

| Control | Shown when | Sends (`set_light`) |
|---|---|---|
| ⏻ | always | `set_power` |
| Auto (switch) | Kasa bulbs with adjustable white | `{circadian: true/false}` |
| Brightness 1–100 % | `dimmable` | `{brightness}` |
| White / Color tabs | the light can do both | the other tab's current slider value |
| Warm ↔ cool, `temp_min`–`temp_max` K | `temp`, White tab | `{color_temp}` |
| Color picker: saturation × brightness square + hue strip | `color`, Color tab | `{hue, saturation, brightness}`, live while dragging |
| Favourites | the bulb has saved presets | that preset's brightness + white or color |

- Sliders update their label while dragging and send **one** request when
  released (`change`, not `input`). A request per pixel of dragging would
  flood the bulb.
- **Color picker.** It works like a paint program's picker. In the square,
  left → right is saturation 0 → 100 % (white → full color) and top →
  bottom is brightness 100 → 1 %. The bottom is 1 %, not black, because 0
  would be off. The strip on the right is hue, 360° at the top down to 0°.
  - **Drawing.** Both are CSS gradients: black rising from the bottom over a
    white → hue gradient, and a rainbow strip. JS only changes the square's
    `--hue` and moves the two thumbs (each filled with the picked color,
    HSV → HSL in `hsvCss`).
  - **Brightness is shared.** The square's up-down is the same thing as the
    Brightness slider, so moving either one moves the other. A light that
    can't dim gets the square without the dark half (`.no-dim`), and the
    square only sets saturation.
  - **Live changes without flooding the bulb.** Unlike the sliders, the
    picker changes the bulb while you drag (`setLightLive`), but never has
    more than one request out. While one is on its way, only the newest
    position is kept, and it goes out when the first is answered, at least
    `LIVE_GAP_MS` (120 ms) apart. Twenty quick moves become two requests.
  - **Holding the thumbs still.** While dragging, or while changes are still
    going out (`pickerDragging`, `live.busy`), `renderLightPanel` leaves the
    picker and Brightness slider alone. Otherwise a reply for an older
    position, or an auto refresh, would pull the thumb back under your
    finger.
  - **Touch.** `touch-action: none` and pointer capture let a finger drag
    without Android scrolling the sheet, and keep the drag going when the
    finger leaves the box.
  - **Keys.** On the square, ←/→ change saturation and ↑/↓ brightness. On
    the strip, ↑/↓ change hue. Shift makes the steps 10 instead of 2.
- Every change also turns the light on, like the Kasa app. The fade is 300 ms.
- **Auto (circadian).** This is the bulb's own automatic mode (probably
  what the Kasa app and SmartThings turn on for automatic temperature;
  not checked against them). The bulb sets its temperature **and**
  brightness from its clock and the location stored at Kasa setup, so it
  keeps working with the app closed and needs no schedule or open port.
  - **On:** `transition_light_state {"mode": "circadian"}`.
  - **Off:** `mode: "normal"` plus the brightness and temperature it has at
    that moment, so the light stays as it looks instead of jumping.
  - **Reading it:** `Light.circadian` comes from `light_state.mode`, or
    from `dft_on_state.mode` while the bulb is off.
  - **Any manual change ends it.** A change sent without `mode` (brightness,
    temperature, color, a favourite) makes the bulb switch back to
    `"normal"` by itself, and the switch follows on the next status.
  - **Tested** on a KL125 (fw 1.1.1) on 2026-12-09. At 6:19 PM in December
    it chose 2700 K at 5 %. Offered for Kasa bulbs (`kind` bulb, not
    strips) that have adjustable white. Others answer "This light has no
    automatic mode".
  - **Where it shows.** Tiles show "On · Auto · 5 %". A group's switch is on
    only when every light is in Auto, and flipping it sends to all of them.
- **Color vs. white:** Kasa bulbs are in white mode when `color_temp` is
  above 0, and in color mode when it's 0. `set_light` sends `color_temp: 0`
  together with hue/saturation; without it the bulb ignores the color.
  Coming from white, the stored saturation is usually 0 (which looks white),
  so a color change without a saturation uses 100 %.
- **Temperature range:** bulbs don't report it, so `temp_range` in `kasa.rs`
  looks it up by model (KL125: 2500–6500 K, KL130: 2500–9000 K, …), with
  2500–6500 K for unknown models. Values outside it are clamped.
- Brightness is clamped to at least 1 %, since 0 % looks off while the bulb
  says it's on.
- **Favourites** are the 4 `preferred_state` entries from `get_sysinfo`,
  the same presets the Kasa app shows.
- Swatches and the badge tint are approximations: white uses a kelvin→RGB
  curve fit, color uses HSL.
- Tuya devices don't have brightness or color in the app yet; `set_light`
  answers with an error for them.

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

## Linux display and GPU rendering

`linux_display_setup()` in `src-tauri/src/main.rs` sets these environment
variables at the very start of `main()`. It has to run there: GTK reads
`GDK_BACKEND` when it starts (inside `run()`), and WebKit's helper processes
inherit the rest.

| Variable                         | Set to                                   | Why |
|----------------------------------|------------------------------------------|-----|
| `GDK_BACKEND`                    | `wayland` on a Wayland session, else `x11` | The AppImage's GTK hook forces `x11`, so the app would always run under XWayland |
| `WEBKIT_DISABLE_DMABUF_RENDERER` | `0`, unless already set                  | With WebKitGTK 2.46+, `1` turns GPU rendering off entirely |
| `WEBKIT_FORCE_DMABUF_RENDERER`   | `1`, unless already set                  | Opts out of Debian's `disable-nvidia-dmabuf` patch in the bundled WebKitGTK, which copies every frame through the CPU on NVIDIA |

A Wayland session is detected by `WAYLAND_DISPLAY`, or by
`XDG_SESSION_TYPE=wayland` with no `DISPLAY`. An inherited `GDK_BACKEND` is
ignored on purpose, because the GTK hook has already overwritten it.

Overrides, from a terminal:

- CPU rendering: `WEBKIT_DISABLE_DMABUF_RENDERER=1 ./TheTimeVortex-SmartHome-….AppImage`
- Shared-memory hand-off (older NVIDIA drivers that show a blank or frozen
  window): `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1 ./TheTimeVortex-SmartHome-….AppImage`

Checking it, while the app runs:

- `/proc/<WebKitWebProcess pid>/maps` lists `libEGL_nvidia` (or Mesa's
  `libgallium`) when the page is drawn on the GPU.
- In the app's own process, a `memfd:WebKitSharedMemory` mapping of 4 MiB or
  more means frames are copied through the CPU; smaller ones are normal IPC.

The same fix is used in the LeviLauncher Linux fork, where it lives in the
AppImage's `AppRun`. Tauri generates its own `AppRun`, so here it is in
`main()` instead.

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

## Scanning

**Scan network** (＋ on Home, `scan_network` in `lib.rs`, helpers in
`scan.rs`) runs these at the same time and takes about 6 s:

| Part | Finds |
|---|---|
| Listen for Tuya broadcasts on UDP 6666/6667/7000 (6 s) | Tuya devices that announce themselves: ID, IP, protocol version |
| Send Kasa's `get_sysinfo` as a UDP broadcast to port 9999 (3 s) | Kasa devices: ID, name, model, IP |
| TCP sweep of the LAN for ports 6668 (Tuya) and 9999 (Kasa) | Devices whose broadcasts didn't get through |

Then:
- Each IP with 9999 open whose Kasa device didn't answer the broadcast is
  asked over TCP who it is (`kasa_identify`, 16 at a time). On this
  developer's Linux PC the broadcast gets **no** replies: ufw drops them,
  because they come back from the bulb's own IP and not the broadcast address
  the request went to. The sweep finds all of them anyway.
- Tuya devices with a key but no known IP are matched to unidentified 6668
  IPs by trying their key (unchanged).
- Saved Kasa devices are matched by ID, and a moved one gets its new IP.

The sweep covers each private LAN up to a /22 (1022 addresses), both ports
in one pass with 256 connections at a time and a 700 ms timeout. Virtual
interfaces (Docker, Tailscale, VPNs) are skipped. The Kasa broadcast goes to
255.255.255.255 and to each LAN's own broadcast address.

**Results.** Each `Found` has `protocol`, `id`, `name` (the saved name, or
the name from the Kasa app), `version` (Tuya), `model` (Kasa) and `saved`.
The Add sheet lists them by IP:
- **Saved** devices are labelled as such.
- **Add** on a Kasa device saves it at once; it said everything the app
  needs. With 2 or more new Kasa devices, **Add all** saves them one at a
  time (each save rewrites the config).
- **Add** on a Tuya device opens the editor with the IP (and ID, if its
  broadcast gave one) filled in, because it still needs a local key.

## Automatic network scans

Routers can give a plug a new IP when its DHCP lease renews or it reconnects,
which leaves the saved IP pointing at nothing or at another device. Two
settings (Settings → Network scan) re-run **Scan network** without the user
doing it. That scan matches devices by ID, so it saves each moved plug's new IP.

| Setting | Config key | Default | What it does |
|---|---|---|---|
| Scan the network automatically | `auto_scan` | off | Scans on a timer. |
| Scan every | `auto_scan_interval` (minutes) | 60 | 5, 15, 30, 60, 360, 720 or 1440. Disabled while the toggle is off. |
| Scan when a device can't be reached | `scan_on_failure` | on | After a refresh of all devices, if any reachable-in-principle device is offline (a Kasa device, or a Tuya one with a local key), scans once and re-checks only the devices whose IP changed. |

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

**Release notes.** The **Release notes** button opens a dialog in the app
(not the browser) with the notes of the version picked in the dropdown. The
dialog grows out of the button and shrinks back into it ([Morph
pop-ups](#morph-pop-ups)). If no
update check has run yet, it runs one first. The notes are the release's
`body` from GitHub's API (`Release.body` in `updates.rs`), which is Markdown.
`renderNotes` in `ui/app.js` renders the common parts: headings, `-`/`*`
lists, `**bold**`, `` `code` ``, code blocks, `---` rules and links. All
text is escaped before formatting, so a release can't inject HTML. Links open
in the browser and only `http(s)` addresses become links. **View on GitHub**
in the dialog opens the release page.

**Version order** (`updates::compare`): the leading `v` is ignored, the numbers
are compared first, and a version without a suffix beats the same version
with one. Suffixes compare piece by piece, letters and numbers separately:
`0.1.0` > `0.1.0-beta1` > `0.1.0-alpha10` > `0.1.0-alpha2`. The running
version is `version` in `src-tauri/Cargo.toml`.
Keep `version` in `src-tauri/tauri.conf.json` the same: the build scripts
name the output files from it, and Tauri uses it for the Windows file
version and Android's `versionCode`. (They had drifted to `0.1.0` before
0.3.0-alpha1.)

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

**Settings → Export & import** (About → ⚙) copies the device list (names, IDs,
protocols, IPs, and for Tuya the local keys, protocol version and switch
data point) and the [groups](#groups) to TheTimeVortex SmartHome on another phone or computer. Settings
such as the theme are not shared. Code: `src-tauri/src/transfer.rs`, plus the
`export_*`, `import_*` and `transfer_cancel` commands in `lib.rs`.

### Export and Import with a 6-digit code

```
Export (e.g. the PC)                         Import (e.g. the phone)
shows "042 917" + QR (SBX1:042917)
                                             scan the QR, or type 042917
                                             → listen on 47820 (…47824 if busy)
search, outgoing only:
 ├─ the local network (same /22 as the scan)
 └─ Tailscale peers (`tailscale status --json`)
SPAKE2 with the code ◀────────────────────────▶ same strong 32-byte key
AES-256-GCM device list ───────────────────────▶ decrypt → preview → Import
"Sent to <ip> ✓" ◀──────────── encrypted "ok"
```

- **The QR is only the code** (`SBX1:` + 6 digits), so it's always small,
  however many devices there are. The old design put the whole device list
  in the QR; with 8 devices it reached about 157 × 157 squares, too dense for
  a camera to read off a screen.
- **The importer listens, the exporter connects out.** Outgoing connections
  pass through firewalls, so any PC can export without opening ports. Ports
  are fixed (47820–47824) because the exporter has to know where to look; a
  random port couldn't be found when the code is typed instead of scanned.
- **Finding the importer.** The exporter connects to every address of its
  local network(s) and every Tailscale peer on all five ports at once (384 at
  a time, 300 ms timeout), then hands each open connection to the protocol.
  It repeats until it succeeds, for up to 2 minutes. Tailscale peers come
  from the `tailscale` command-line tool on desktops; without it, only the
  local network is searched. Android can't run that tool, so phone → phone
  only works on the same Wi-Fi.
- **Why 6 digits are safe.** The code is never the key. Both sides run SPAKE2
  (crate `spake2`), a password-authenticated key exchange: each sends one
  33-byte message and both get the same 32-byte key only if their codes
  match. A recording of the traffic can't be used to test codes afterwards.
  Someone pretending to be the other side gets one guess per attempt:
  **Import stops at the first wrong code** (usually a typo, so you just enter
  it again), and Export gives up after 3.
- **Encryption.** The device list (the same `SB1:` text code as below) is sent
  with AES-256-GCM using that key. The importer answers with an encrypted
  `ok`, which only works with the right key, so Export only reports success
  when the right device received it. Each transfer has a fresh key and each
  direction sends one message, so the fixed nonces are never reused.
- **Wire format** over TCP, every message is a 4-byte big-endian length plus
  bytes: `SBX1`+SPAKE2 msg →, ← `SBX1`+SPAKE2 msg, encrypted list →,
  ← encrypted `ok`. Each step has an 8 s timeout. Connections that don't speak
  this (port scans, other programs) are dropped without counting as a guess.
- **Lifetime.** Both dialogs count down 2:00. Closing a dialog cancels the
  transfer (`transfer_cancel`), and starting a new one cancels the old one.
- **Scanning** uses `tauri-plugin-barcode-scanner` in *windowed* mode: the
  camera is drawn behind the page, which turns transparent
  (`html.scanning`), so the app's Cancel button stays on top. An `SBX1:` QR
  fills in the code and starts the import; an old `SB1:` QR imports directly.

### Importing on a Linux PC with a firewall

Importing only works if the other device can connect *in*. Before
listening, `listen_check` looks for a firewall without needing root:

| Firewall | How it's detected | Allowed when |
|---|---|---|
| ufw | `/etc/ufw/ufw.conf` has `ENABLED=yes` and `/etc/default/ufw` has an input policy other than `ACCEPT` | a rule in `/etc/ufw/user.rules` or `user6.rules` accepts TCP on 47820 (any interface) |
| firewalld | `systemctl is-active firewalld` | `firewall-cmd --query-port=47820/tcp` says yes |

If a firewall would block it, Import can't start yet, and the dialog says so
in one line (exporting still works). There are three ways on:

1. **Open the firewall for this import** (shown when `pkexec` exists).
   One password prompt through the desktop's polkit dialog, then the ports
   close again by themselves (`firewall_open_temp` / `firewall_close_temp`,
   `TempOpen` in `transfer.rs`):
   - **ufw** has no timed rules, so `pkexec /bin/sh -c <script>` runs a
     tiny root script: `ufw allow proto tcp to any port 47820:47824`, wait
     until a "done" file exists (the app creates it in the temp folder when
     the import ends, succeeds or is closed) or 135 s pass, then
     `ufw delete allow …`. The script does the cleanup, so the ports close
     even if the app crashes, and the password is asked only once.
   - **firewalld** has timed rules: `pkexec firewall-cmd
     --add-port=47820-47824/tcp --timeout=135s`.
   - The app waits up to 90 s for the password, re-reading the firewall
     every 0.5 s. A cancelled prompt shows "The firewall wasn't changed".
2. **A text code** from the other device (always works, no ports).
3. **Open it permanently (not recommended)**: commands to copy (ufw:
   Tailscale-only or every network, plus undo; firewalld: add/remove), then
   **Check again**. Not recommended because the ports stay open.

Raw nftables/iptables rules can't be read without root, so they aren't
detected.

Windows shows its own "Allow access?" prompt the first time something
listens. Android has no incoming firewall.

### Text code (fallback)

Under **Can't connect? Use a text code instead**: **Copy text code** copies
the whole list as text (`SB1:…`) to the clipboard, and the box below takes a
pasted one. It works with no network connection between the devices at all,
for example when the receiving PC has a firewall. It contains the local keys
in readable form, so send it only to yourself.

Importing (either way) shows what will change first, then adds new devices
and updates existing ones by device ID. It **never removes** a device. Empty
fields (for example a device with no IP yet) don't overwrite what's already
there, and `auto` doesn't overwrite a detected protocol version.

### Format

`SB1:` + URL-safe base64 (no padding) of `{"devices":[…]}`, using the same
device fields as the config file. `SB1` is a format version: a future format
would use `SB2:` so old codes are never misread. Adding the `protocol` field
in 0.3.0 didn't need `SB2`: older versions ignore fields they don't know, and
codes from before 0.3.0 get their protocol filled in the same way as old
configs (see [Device protocols](#device-protocols)). Code: `src-tauri/src/share.rs`
(encode, decode and validate, merge) and the `share_code`,
`preview_share` and `import_share` commands in `lib.rs`.

### Files

- `src-tauri/Cargo.toml`: `qrcode` (SVG only), `base64` and `spake2`; the
  scanner plugin is a phone-only dependency.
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
  Move the devices over with a text code (the old app only has those), then uninstall the old app.
- The Kotlin package folder is
  `src-tauri/gen/android/app/src/main/java/com/thetimevortex/smarthome/`.
- The release signing key's alias is still `switchboard`. It's only a label
  inside `android-keystore/`, and changing it would break signing.
- App icons are generated from `src-tauri/app-icon.png` with
  `cargo tauri icon src-tauri/app-icon.png`; the UI uses a 256 px copy in
  `ui/icon.png`.
