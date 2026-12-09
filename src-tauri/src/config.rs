//! Saved devices and settings, stored as JSON in the app's config directory.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    /// Tuya device id ("Virtual ID" in Smart Life).
    pub id: String,
    pub name: String,
    /// 16-character local key used to encrypt local traffic.
    pub key: String,
    /// LAN IP address. Empty until found.
    pub ip: String,
    /// "auto", "3.3", "3.4" or "3.5".
    pub version: String,
    /// Data point that switches the outlet. Empty = detect automatically.
    pub switch_dp: String,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            key: String::new(),
            ip: String::new(),
            version: "auto".into(),
            switch_dp: String::new(),
        }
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
    pub show_details: bool,
    pub check_updates_on_launch: bool,
    /// Update channel: false = releases only, true = pre-releases only.
    pub update_prerelease: bool,
    /// Scan the network on a timer, so devices whose IP changed are found again.
    pub auto_scan: bool,
    /// Minutes between automatic scans (used when `auto_scan` is on).
    pub auto_scan_interval: u32,
    /// Scan once when a saved device can't be reached, then retry it.
    pub scan_on_failure: bool,
    /// Remembered for the Tuya cloud import form (the secret is never saved).
    pub cloud_region: String,
    pub cloud_access_id: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "amethyst".into(),
            refresh_interval: 30,
            refresh_on_launch: true,
            confirm_all_off: true,
            show_details: true,
            check_updates_on_launch: false,
            update_prerelease: false,
            auto_scan: false,
            auto_scan_interval: 60,
            scan_on_failure: true,
            cloud_region: "us".into(),
            cloud_access_id: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub devices: Vec<Device>,
    pub settings: Settings,
}

impl Config {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("config.json")
    }

    pub fn load(dir: &Path) -> Config {
        let path = Self::path(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(cfg) => cfg,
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
