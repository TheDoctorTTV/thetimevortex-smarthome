//! Saved devices and settings, stored as JSON in the app's config directory.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The local protocols the app can talk. A device's `protocol` is one of these,
/// or empty when nobody has chosen it yet. There is deliberately no default.
pub const PROTOCOL_TUYA: &str = "tuya";
pub const PROTOCOL_KASA: &str = "kasa";
pub const PROTOCOLS: [&str; 2] = [PROTOCOL_TUYA, PROTOCOL_KASA];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    /// The device's own ID (Tuya: the "Virtual ID" in Smart Life; Kasa: `deviceId`).
    pub id: String,
    pub name: String,
    /// How to talk to it: one of `PROTOCOLS`, or empty = not chosen yet.
    /// Kept as text, not an enum, so a config or share code from a newer
    /// version with a protocol this one doesn't know still loads.
    pub protocol: String,
    /// LAN IP address. Empty until found.
    pub ip: String,
    /// Tuya only: 16-character local key used to encrypt local traffic.
    pub key: String,
    /// Tuya only: "auto", "3.3", "3.4" or "3.5".
    pub version: String,
    /// Tuya only: data point that switches the outlet. Empty = detect automatically.
    pub switch_dp: String,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            protocol: String::new(),
            ip: String::new(),
            key: String::new(),
            version: "auto".into(),
            switch_dp: String::new(),
        }
    }
}

impl Device {
    /// Fill in an empty `protocol` when the device's other fields prove which
    /// one it uses. Only Tuya has a local key, protocol version or switch data
    /// point, so any of those means Tuya. With no evidence it stays empty, and
    /// the user picks it. Returns true if it changed.
    ///
    /// Configs and share codes from before 0.3.0 have no `protocol` field;
    /// every device in them was Tuya and has a key, so they come out as Tuya.
    pub fn infer_protocol(&mut self) -> bool {
        self.protocol = self.protocol.trim().to_lowercase();
        if !self.protocol.is_empty() {
            return false;
        }
        let tuya = !self.key.trim().is_empty()
            || !self.switch_dp.trim().is_empty()
            || !matches!(self.version.trim(), "" | "auto");
        if tuya {
            self.protocol = PROTOCOL_TUYA.into();
        }
        tuya
    }

    pub fn is_tuya(&self) -> bool {
        self.protocol == PROTOCOL_TUYA
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    /// Seconds between automatic status refreshes; 0 = off.
    pub refresh_interval: u32,
    pub refresh_on_launch: bool,
    pub confirm_all_off: bool,
    /// Windows and Linux only: launch when the user logs in.
    pub start_with_system: bool,
    /// Windows and Linux only: a launch at login stays hidden in the tray.
    pub start_minimized: bool,
    /// Windows and Linux only: the window's X hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Update channel: false = releases only, true = pre-releases only.
    pub update_prerelease: bool,
    /// The version whose launch update dialog was skipped ("" = none). That
    /// version won't open the dialog again; a newer one will.
    pub update_skipped: String,
    /// Minutes between automatic network scans, so devices whose IP changed
    /// are found again; 0 = off.
    pub auto_scan_interval: u32,
    /// Only read, never written: configs before 0.3.1-alpha2 had a separate
    /// on/off switch for automatic scans. `Config::load` folds `false` into
    /// `auto_scan_interval = 0`.
    #[serde(skip_serializing)]
    pub auto_scan: Option<bool>,
    /// Scan once when a saved device can't be reached, then retry it.
    pub scan_on_failure: bool,
    /// Remembered for the Tuya cloud import form (the secret is never saved).
    pub cloud_region: String,
    pub cloud_access_id: String,
    /// Debug → Verbose logging: extra VERBOSE lines (logger.rs). Turned off
    /// when the Debug tab is hidden.
    pub verbose_logging: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "amethyst".into(),
            refresh_interval: 30,
            refresh_on_launch: true,
            confirm_all_off: true,
            start_with_system: false,
            start_minimized: false,
            close_to_tray: false,
            update_prerelease: false,
            update_skipped: String::new(),
            auto_scan_interval: 0,
            auto_scan: None,
            scan_on_failure: true,
            cloud_region: "us".into(),
            cloud_access_id: String::new(),
            verbose_logging: false,
        }
    }
}

/// A named set of devices controlled together (one tile on Home, one light
/// panel for all of them). Members are device IDs; a device can be in
/// several groups.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Made by the app ("g" + 8 hex digits), never shown.
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}

/// A room: its own tab on Home, only for organizing (unlike a group, it
/// doesn't control anything together). Members are group and device IDs in
/// the room's own tile order (groups still show before devices). A device
/// or group is in one room at most; the Home tab shows everything.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    /// Made by the app ("r" + 8 hex digits), never shown.
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}

// `#[serde(default)]` on the struct: configs from before groups (or rooms)
// existed have no `groups` (`rooms`) field and still load, with none.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub devices: Vec<Device>,
    pub groups: Vec<Group>,
    pub rooms: Vec<Room>,
    pub settings: Settings,
}

impl Config {
    /// Keeps groups pointing at real devices: drops members that aren't in
    /// the device list (removed devices), duplicates, and groups left with
    /// no members. Returns how many groups were dropped.
    pub fn tidy_groups(&mut self) -> usize {
        let ids: std::collections::HashSet<&str> = self.devices.iter().map(|d| d.id.as_str()).collect();
        for g in &mut self.groups {
            let mut seen = std::collections::HashSet::new();
            g.members.retain(|m| ids.contains(m.as_str()) && seen.insert(m.clone()));
        }
        let before = self.groups.len();
        self.groups.retain(|g| !g.members.is_empty());
        before - self.groups.len()
    }

    /// Keeps rooms pointing at real devices and groups, each listed once,
    /// and each in one room at most (the first room that lists it keeps it).
    /// A room left empty stays: only the user removes a room.
    pub fn tidy_rooms(&mut self) {
        let ids: std::collections::HashSet<&str> =
            self.devices.iter().map(|d| d.id.as_str()).chain(self.groups.iter().map(|g| g.id.as_str())).collect();
        let mut seen = std::collections::HashSet::new();
        for r in &mut self.rooms {
            r.members.retain(|m| ids.contains(m.as_str()) && seen.insert(m.clone()));
        }
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join("config.json")
    }

    pub fn load(dir: &Path) -> Config {
        let path = Self::path(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(mut cfg) => {
                    // Before 0.3.1-alpha2 automatic scans had their own switch;
                    // now an interval of 0 means off. Saved without it from now on.
                    if cfg.settings.auto_scan.take() == Some(false) {
                        cfg.settings.auto_scan_interval = 0;
                    }
                    // Older configs have no protocol field: fill it in where it's provable.
                    let filled = cfg.devices.iter_mut().map(Device::infer_protocol).filter(|&changed| changed).count();
                    if filled > 0 {
                        crate::info!("Set the protocol of {filled} older device(s) to Tuya");
                        if let Err(e) = cfg.save(dir) {
                            crate::warn!("Couldn't save the updated config: {e}");
                        }
                    }
                    cfg
                }
                Err(e) => {
                    crate::warn!("Config file is invalid ({e}); starting fresh");
                    let _ = std::fs::rename(&path, dir.join("config.invalid.json"));
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join("config.json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, Self::path(dir)).map_err(|e| e.to_string())
    }
}

/// Sorts `items` into the order of `ids`. Items whose ID isn't listed keep
/// their old order after the listed ones, and unknown IDs are ignored, so a
/// stale list from the UI can never lose or duplicate anything.
pub fn reorder_by<T>(items: &mut Vec<T>, ids: &[String], id: impl Fn(&T) -> &String) {
    let rank = |t: &T| ids.iter().position(|x| x == id(t)).unwrap_or(usize::MAX);
    // sort_by_key is stable: unlisted items (all usize::MAX) stay in order.
    items.sort_by_key(|t| rank(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorders_by_ids() {
        let mut v: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let ids: Vec<String> = ["c", "a", "zzz"].iter().map(|s| s.to_string()).collect();
        reorder_by(&mut v, &ids, |s| s);
        assert_eq!(v, ["c", "a", "b", "d"]);
    }
}
