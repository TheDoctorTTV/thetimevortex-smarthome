# Changelog

Each `## [<version>]` section becomes the notes of the GitHub release tagged
`v<version>` (.github/workflows/release.yml). Collect changes under
`[Unreleased]`; at release time rename it to the version and date, and add a
new empty `[Unreleased]` above it.

## [Unreleased]

## [1.0.0-beta1] - 2026-12-14

### Added 
- Update popup on startup when there is an update available, with the option to skip that version.
- Rooms: organize your devices and groups into tabs on the home page. Each room has its own order, and rooms are included in export and import.
- Animations for switching tabs, edit mode, refresh, adding devices and adding to a room.
- Swipe left or right on the home page to switch tabs on mobile (not in edit mode).

### Fixed
- Importing no longer duplicates groups you already have.

### Changes
- More logging for export and import, including when nothing new was imported, timeouts and cancels.
- Confirm dialogs now log what you picked.
- Cleaned up about page.
- Check for updates and install merged into one button.
- Pre-releases toggle moved to settings.
- GitHub button is now an icon next to the version.
- Home page header and banner merged into one, with edit, refresh, add, all off and all on in it. All off and all on only affect the open tab.
- New icons from Tabler Icons.

### Removed
- Version dropdown, you can't install older versions from the app anymore.
- Reinstall button.
- Downgrading on Android.
- On count, drawing and last refreshed from the home banner.

## [0.3.1-alpha2] - 2026-12-13

### Fixed
- Page transition animation on about and settings.

### Changes
- Cleaned up settings page.
- Scan the network automatically, moved to the dropdown.
- Logs now mask device names, group names and your user folder.

### Added
- Verbose logging in the debug page which logs anonymous data. Sensitive information redacted or never logged.

### Removed
- Check for updates on startup, this is the default behavior now.
- Show IP and protocol on cards, they are always shown.

## [0.3.1-alpha1] - 2026-12-10

### Added

- **Light groups:** control several lights together from one tile.
- **Auto (circadian) mode:** lights change color temperature through the day.
- **New color picker.**
- **System tray (Windows/Linux):** the app can start with the system, start minimized, and keep running in the tray when you close the window.
- **Release notes in the app:** they now open in a dialog inside the app.
- **Save log:** the Console's Save button writes the log to your Downloads folder.

### Changed

- Drag-to-reorder works better.
- The UI got a general polish.
- The log has more detail (device response times, setting changes, tray events, startup info) and keeps up to 3000 lines, with a date line whenever the day changes.

### Fixed

- Rendering on Linux with NVIDIA GPUs.

## [0.3.0-alpha1] - 2026-12-09

### Added

- **TP-Link Kasa:** bulbs, light strips and plugs. Found by the network scan, added in one tap.
- **Light panel:** brightness, warm ↔ cool, color and Kasa favourites.
- **Export & Import** with a 6-digit code over Wi-Fi or Tailscale, encrypted. A text code is still there as a fallback.
- **New layout:** Devices merged into Home with edit and add; Settings moved behind gear icon on About.
- **Hidden Debug tab:** tap the About icon 7 times.

### Notes

- Existing devices carry over automatically.
- Not supported yet: newer Kasa firmware (KLAP), Kasa power strips.

[Unreleased]: https://github.com/TheDoctorTTV/thetimevortex-smarthome/compare/v0.3.1-alpha2...HEAD
[0.3.1-alpha2]: https://github.com/TheDoctorTTV/thetimevortex-smarthome/compare/v0.3.1-alpha1...v0.3.1-alpha2
[0.3.1-alpha1]: https://github.com/TheDoctorTTV/thetimevortex-smarthome/compare/v0.3.0-alpha1...v0.3.1-alpha1
[0.3.0-alpha1]: https://github.com/TheDoctorTTV/thetimevortex-smarthome/releases/tag/v0.3.0-alpha1
