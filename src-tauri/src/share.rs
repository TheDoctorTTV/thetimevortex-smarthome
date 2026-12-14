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

use crate::config::{Config, Device, Group, Room};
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
    /// Came in 1.0.0-beta1; same as `groups` for older codes and versions.
    #[serde(default)]
    pub rooms: Vec<Room>,
}

/// The share code for these devices, groups and rooms.
pub fn encode(cfg: &Config) -> Result<String, String> {
    let payload = Payload { devices: cfg.devices.clone(), groups: cfg.groups.clone(), rooms: cfg.rooms.clone() };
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
    // Rooms the same; members are checked after merging (Config::tidy_rooms).
    let rooms = payload
        .rooms
        .into_iter()
        .map(|mut r| {
            r.id = r.id.trim().to_string();
            r.name = r.name.trim().to_string();
            r
        })
        .filter(|r| !r.id.is_empty() && !r.name.is_empty())
        .collect();
    Ok(Payload { devices: out, groups, rooms })
}

#[derive(Default, Serialize)]
pub struct MergeResult {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub groups_added: usize,
    pub groups_updated: usize,
    /// Same ID and nothing changed.
    pub groups_unchanged: usize,
    /// Incoming groups left out because a matching one is already here
    /// under another ID (see `same_set`).
    pub groups_skipped: usize,
    pub rooms_added: usize,
    pub rooms_updated: usize,
    pub rooms_unchanged: usize,
    /// Already here under another ID (`same_set`), or nothing left in it
    /// because all its items are in rooms here already.
    pub rooms_skipped: usize,
}

/// Add new devices and groups, and update known ones (matched by ID). Never
/// removes a device or a group, and never moves one: known ones keep their
/// place on Home, new ones go at the end. Empty incoming device fields (e.g.
/// no IP yet) don't overwrite what's already here; a known group takes the
/// incoming name and members. A group that isn't known by ID but matches one
/// here (`same_set`) is skipped, so importing doesn't duplicate it.
///
/// Rooms the same way. On top of that, where things are here wins: an item
/// already in a room here stays there, so an incoming room only gets items
/// that aren't in a room yet. Incoming rooms that list a skipped group get
/// the matching group here instead.
pub fn merge(into: &mut Config, incoming: Payload) -> MergeResult {
    let mut r = merge_devices(&mut into.devices, incoming.devices);
    // Incoming group ID → the matching group here, for skipped groups.
    let mut same_as = std::collections::HashMap::new();
    for new in incoming.groups {
        if let Some(old) = into.groups.iter_mut().find(|g| g.id == new.id) {
            if *old != new {
                *old = new;
                r.groups_updated += 1;
            } else {
                r.groups_unchanged += 1;
            }
        } else if let Some(here) = into.groups.iter().find(|g| same_set(&g.name, &g.members, &new.name, &new.members)) {
            same_as.insert(new.id.clone(), here.id.clone());
            r.groups_skipped += 1;
        } else {
            // Checked against groups added just before it too, so a code
            // with the same group twice only adds it once.
            into.groups.push(new);
            r.groups_added += 1;
        }
    }
    into.tidy_groups();

    for mut new in incoming.rooms {
        for m in &mut new.members {
            if let Some(here) = same_as.get(m) {
                *m = String::clone(here);
            }
        }
        // Items already in another room here stay where they are.
        new.members.retain(|m| !into.rooms.iter().any(|x| x.id != new.id && x.members.contains(m)));
        if let Some(old) = into.rooms.iter_mut().find(|x| x.id == new.id) {
            if *old != new {
                *old = new;
                r.rooms_updated += 1;
            } else {
                r.rooms_unchanged += 1;
            }
        } else if new.members.is_empty()
            || into.rooms.iter().any(|x| same_set(&x.name, &x.members, &new.name, &new.members))
        {
            r.rooms_skipped += 1;
        } else {
            into.rooms.push(new);
            r.rooms_added += 1;
        }
    }
    into.tidy_rooms();
    r
}

/// Each install makes its own group and room IDs, so the same group or room
/// made on two installs has two IDs. It still counts as the same when the
/// names match (ignoring case and outer spaces) or the members do (in any
/// order).
fn same_set(a_name: &str, a_members: &[String], b_name: &str, b_members: &[String]) -> bool {
    fn members(m: &[String]) -> std::collections::HashSet<&str> {
        m.iter().map(String::as_str).collect()
    }
    let (a, b) = (a_name.trim().to_lowercase(), b_name.trim().to_lowercase());
    (!a.is_empty() && a == b) || members(a_members) == members(b_members)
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
