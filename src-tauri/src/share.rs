//! Copying the device list to another install as a share code.
//!
//! A share code is `SB1:` followed by the device list (and groups) as
//! URL-safe base64 JSON.
//! It's shown as a QR code (phones scan it) and as text (to paste on a PC).
//! `SB1` is a format version, so the format can change later without old
//! codes being misread.
//!
//! The code contains the local keys in readable form: anyone who has it can
//! control the devices from the same network. The UI only shows it on request
//! and hides it again after a minute.

use crate::config::{Config, Device, Group};
use crate::tuya;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use qrcode::{render::svg, EcLevel, QrCode};
use serde::{Deserialize, Serialize};

const PREFIX: &str = "SB1:";
const VERSIONS: [&str; 4] = ["auto", "3.3", "3.4", "3.5"];

/// What a share code carries. `groups` came later: codes without it still
/// read (`serde(default)`), and older versions reading a newer code just
/// ignore the field, so the format stays `SB1`.
#[derive(Default, Serialize, Deserialize)]
pub struct Payload {
    pub devices: Vec<Device>,
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// The share code for these devices and groups.
pub fn encode(cfg: &Config) -> Result<String, String> {
    let payload = Payload { devices: cfg.devices.clone(), groups: cfg.groups.clone() };
    let json = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(json)))
}

/// The share code drawn as an SVG QR code (black on white, so any camera reads it).
pub fn qr_svg(code: &str) -> Result<String, String> {
    let qr = QrCode::with_error_correction_level(code.as_bytes(), EcLevel::M)
        .map_err(|e| format!("Too many devices to fit in one QR code ({e}). Use the text code instead."))?;
    Ok(qr
        .render::<svg::Color>()
        .min_dimensions(260, 260)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build())
}

/// Read a share code back into devices and groups, checking every field
/// before anything is saved.
pub fn decode(code: &str) -> Result<Payload, String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let body = code
        .strip_prefix(PREFIX)
        .ok_or("That isn't a TheTimeVortex SmartHome share code (it should start with SB1:)")?;
    let json = URL_SAFE_NO_PAD
        .decode(body.trim_end_matches('='))
        .map_err(|_| "The share code is damaged or incomplete. Copy it again.")?;
    let payload: Payload =
        serde_json::from_slice(&json).map_err(|_| "The share code is damaged or incomplete. Copy it again.")?;

    let mut out = Vec::with_capacity(payload.devices.len());
    for mut d in payload.devices {
        d.id = d.id.trim().to_string();
        d.name = d.name.trim().to_string();
        d.key = d.key.trim().to_string();
        d.ip = d.ip.trim().to_string();
        // Codes from before 0.3.0 have no protocol; fill it in where it's provable.
        d.infer_protocol();
        if d.id.is_empty() {
            return Err("The share code has a device without an ID".into());
        }
        if d.is_tuya() && !d.key.is_empty() {
            tuya::parse_key(&d.key).map_err(|e| format!("{}: {e}", d.id))?;
        }
        if !VERSIONS.contains(&d.version.as_str()) {
            d.version = "auto".into();
        }
        out.push(d);
    }
    if out.is_empty() {
        return Err("The share code has no devices in it".into());
    }
    // Groups need an ID and a name; members are checked against the device
    // list after merging (Config::tidy_groups).
    let groups = payload
        .groups
        .into_iter()
        .map(|mut g| {
            g.id = g.id.trim().to_string();
            g.name = g.name.trim().to_string();
            g
        })
        .filter(|g| !g.id.is_empty() && !g.name.is_empty())
        .collect();
    Ok(Payload { devices: out, groups })
}

#[derive(Default, Serialize)]
pub struct MergeResult {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub groups_added: usize,
    pub groups_updated: usize,
}

/// Add new devices and groups, and update known ones (matched by ID). Never
/// removes a device or a group. Empty incoming device fields (e.g. no IP
/// yet) don't overwrite what's already here; a known group takes the
/// incoming name and members.
pub fn merge(into: &mut Config, incoming: Payload) -> MergeResult {
    let mut r = merge_devices(&mut into.devices, incoming.devices);
    for new in incoming.groups {
        match into.groups.iter_mut().find(|g| g.id == new.id) {
            None => {
                into.groups.push(new);
                r.groups_added += 1;
            }
            Some(old) if *old != new => {
                *old = new;
                r.groups_updated += 1;
            }
            Some(_) => {}
        }
    }
    into.tidy_groups();
    r
}

fn merge_devices(into: &mut Vec<Device>, incoming: Vec<Device>) -> MergeResult {
    let mut r = MergeResult::default();
    for new in incoming {
        let Some(old) = into.iter_mut().find(|d| d.id == new.id) else {
            into.push(new);
            r.added += 1;
            continue;
        };
        let before = format!("{old:?}");
        if !new.name.is_empty() {
            old.name = new.name;
        }
        if !new.protocol.is_empty() {
            old.protocol = new.protocol;
        }
        if !new.key.is_empty() {
            old.key = new.key;
        }
        if !new.ip.is_empty() {
            old.ip = new.ip;
        }
        if new.version != "auto" {
            old.version = new.version;
        }
        if !new.switch_dp.is_empty() {
            old.switch_dp = new.switch_dp;
        }
        if format!("{old:?}") == before {
            r.unchanged += 1;
        } else {
            r.updated += 1;
        }
    }
    r
}
