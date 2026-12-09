# Switchboard: Docs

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
- **Home.** Modeled on the Smart Life home screen: a large page title with a
  round refresh button, then a grid of tiles.
  - The first tile is the **summary** (plugs on, power draw, status, last
    refresh). It's tinted with the theme accent.
  - Each plug gets a tile with an outlet badge (top left), a power button
    (top right), and the name and state at the bottom.
  - `#plug-grid` uses `display: contents`, so the plug tiles share one grid
    with the summary tile (`#tiles`).
  - **All off / All on** sit below the grid and are hidden when there are no
    devices.
- **Themes.** All colors come from the 10 theme variables (`--bg`, `--deep`,
  `--accent`, `--accent2`, `--tile`), so every new element follows the
  selected theme.

## Build scripts

`build-linux.sh`, `build-windows.sh` and `build-android.sh` each build one
platform; `build-all.sh` runs all three in that order and stops at the first
failure.

The three platform scripts `source build-common.sh`, which holds the shared helpers:

- `say` / `fail`: coloured status and error lines.
- `distro_family`: reads `ID` and `ID_LIKE` from `/etc/os-release` and returns
  `arch`, `debian` (includes Ubuntu and derivatives), `fedora` or `unknown`.
- `install_cmd <need>...`: prints the install command for this distro, for
  example `install_cmd linux-libs` gives `sudo apt install libwebkit2gtk-4.1-dev …`
  on Debian. The package names per distro live in `pkgs_for`. Needs not listed
  there (`clang`, `lld`, `llvm`, `unzip`) use the same name everywhere. On an
  unknown distro it prints the Arch names and links Tauri's prerequisites page.

To support another distro, add a case to `distro_family`, its package names to
`pkgs_for`, and its package manager to `install_cmd`.

`build-android.sh` finds JDK 21 (or 17) under `/usr/lib/jvm/java-21-openjdk*`,
which matches both the Arch/Fedora folder name and Debian's
`java-21-openjdk-amd64`. Set `JAVA_HOME` to override.
