#[macro_use]
mod logger;
mod cloud;
mod config;
#[cfg(any(target_os = "windows", target_os = "linux"))]
mod desktop;
mod kasa;
mod scan;
mod share;
mod system;
mod transfer;
mod tuya;
mod updates;

use config::{Config, Device, Group, Room, Settings, PROTOCOLS, PROTOCOL_KASA, PROTOCOL_TUYA};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Manager, State};

/// GitHub repository used by "Check for updates" and the GitHub button.
pub const REPO: &str = "TheDoctorTTV/thetimevortex-smarthome";

struct AppState {
    dir: PathBuf,
    cfg: Mutex<Config>,
    /// Tuya devices handle one connection at a time; serialize per IP.
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Cancels the running Export or Import (only one runs at a time).
    transfer: Mutex<Option<Arc<tokio::sync::Notify>>>,
    /// Firewall ports opened for the current import (Linux), closed after it.
    firewall_open: Mutex<Option<transfer::TempOpen>>,
}

impl AppState {
    fn config(&self) -> Config {
        self.cfg.lock().unwrap().clone()
    }

    fn update<F: FnOnce(&mut Config)>(&self, f: F) -> Result<Config, String> {
        let mut cfg = self.cfg.lock().unwrap();
        f(&mut cfg);
        logger::sync(&cfg);
        cfg.save(&self.dir)?;
        Ok(cfg.clone())
    }

    fn device_lock(&self, ip: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .unwrap()
            .entry(ip.to_string())
            .or_default()
            .clone()
    }
}

#[derive(Serialize)]
struct DeviceStatus {
    id: String,
    online: bool,
    on: Option<bool>,
    switch_dp: Option<String>,
    version: Option<String>,
    /// Model name the device reports (Kasa), e.g. "KL125(US)".
    model: Option<String>,
    /// "bulb", "strip" or "plug" when the protocol says (Kasa); picks the tile icon.
    kind: Option<String>,
    /// Lights: current setting, what they can do, and saved presets.
    light: Option<kasa::Light>,
    /// Watts, for plugs with energy monitoring.
    power: Option<f64>,
    error: Option<String>,
}

impl DeviceStatus {
    fn failed(id: &str, error: String) -> Self {
        DeviceStatus {
            id: id.to_string(),
            online: false,
            on: None,
            switch_dp: None,
            version: None,
            model: None,
            kind: None,
            light: None,
            power: None,
            error: Some(error),
        }
    }
}

/// Which data point turns the outlet on/off.
fn pick_switch_dp(configured: &str, dps: &Map<String, Value>) -> Option<String> {
    if !configured.trim().is_empty() {
        return Some(configured.trim().to_string());
    }
    for k in ["1", "20"] {
        if dps.get(k).is_some_and(Value::is_boolean) {
            return Some(k.to_string());
        }
    }
    dps.iter()
        .filter(|(_, v)| v.is_boolean())
        .map(|(k, _)| k.clone())
        .min_by_key(|k| k.parse::<u32>().unwrap_or(u32::MAX))
}

/// Typical Tuya energy-monitoring plugs: 18 = current (mA), 19 = power (0.1 W).
fn power_watts(dps: &Map<String, Value>) -> Option<f64> {
    dps.get("18")?.as_f64()?;
    Some(dps.get("19")?.as_f64()? / 10.0)
}

/// What to do before reading a device's state back.
enum Act {
    Read,
    Power(bool),
    /// Brightness / color / temperature (lights only).
    Light(kasa::LightChange),
}

/// Query a device, optionally switching or changing it first.
async fn talk(state: &AppState, id: &str, act: Act) -> DeviceStatus {
    let Some(dev) = state.config().devices.into_iter().find(|d| d.id == id) else {
        return DeviceStatus::failed(id, "Unknown device".into());
    };
    let label = if dev.name.is_empty() { dev.id.clone() } else { dev.name.clone() };
    if !dev.protocol.is_empty() && dev.ip.trim().is_empty() {
        return DeviceStatus::failed(id, "No IP address yet. Use ＋ → Scan network on Home.".into());
    }
    let what = match &act {
        Act::Read => "read",
        Act::Power(true) => "turn on",
        Act::Power(false) => "turn off",
        Act::Light(_) => "light change",
    };
    let started = std::time::Instant::now();
    let status = talk_protocol(state, &dev, &label, act).await;
    let ms = started.elapsed().as_millis();
    let proto = if dev.protocol.is_empty() { "no protocol" } else { dev.protocol.as_str() };
    if status.online {
        let power = match status.on {
            Some(true) => "on",
            Some(false) => "off",
            None => "state unknown",
        };
        let watts = status.power.map(|w| format!(", {w} W")).unwrap_or_default();
        debug!("{label} ({proto}, {}): {what} OK in {ms} ms, {power}{watts}", dev.ip.trim());
    } else {
        // The reason itself is logged as a warning where it happened.
        debug!("{label} ({proto}, {}): {what} failed after {ms} ms", dev.ip.trim());
    }
    if logger::verbose() {
        if let Ok(json) = serde_json::to_string(&status) {
            verbose!("{label} reply: {json}");
        }
    }
    status
}

async fn talk_protocol(state: &AppState, dev: &Device, label: &str, act: Act) -> DeviceStatus {
    let id = dev.id.as_str();
    match dev.protocol.as_str() {
        PROTOCOL_TUYA => match act {
            Act::Read => talk_tuya(state, dev, label, None).await,
            Act::Power(on) => talk_tuya(state, dev, label, Some(on)).await,
            Act::Light(_) => DeviceStatus::failed(id, "Brightness and color aren't supported for Tuya devices yet".into()),
        },
        PROTOCOL_KASA => talk_kasa(state, dev, label, act).await,
        "" => DeviceStatus::failed(id, "Choose this device's protocol: ✎ on Home, then tap the device.".into()),
        other => DeviceStatus::failed(id, format!("This version can't control \"{other}\" devices yet.")),
    }
}

/// Kasa: read the device's info, switch or change it if asked, read it again.
async fn talk_kasa(state: &AppState, dev: &Device, label: &str, act: Act) -> DeviceStatus {
    let id = dev.id.as_str();
    let ip = dev.ip.trim();
    let lock = state.device_lock(ip);
    let _guard = lock.lock().await;
    let wait = Duration::from_secs(5);

    let result = async {
        let mut info = kasa::get_info(ip, wait).await?;
        // The router may have given this IP to another Kasa device since.
        // Never switch a device that isn't the one the user tapped.
        if info.id != id {
            let who = if info.alias.is_empty() { info.id.clone() } else { format!("\"{}\"", info.alias) };
            return Err(format!("A different Kasa device ({who}) now answers at {ip}. Scan the network to find this one."));
        }
        match &act {
            Act::Read => {}
            Act::Power(on) => kasa::set_power(ip, info.kind, *on, wait).await?,
            Act::Light(change) => {
                let light = info.light.as_ref().ok_or("This device isn't a light")?;
                kasa::set_light(ip, info.kind, light, change, wait).await?;
            }
        }
        if !matches!(act, Act::Read) {
            info = kasa::get_info(ip, wait).await?;
        }
        Ok::<_, String>(info)
    }
    .await;

    match result {
        Ok(info) => {
            match &act {
                Act::Read => {}
                Act::Power(want) => info!("{label} turned {}", if *want { "on" } else { "off" }),
                Act::Light(c) => info!("{label}: {}", c.describe()),
            }
            DeviceStatus {
                id: id.to_string(),
                online: true,
                on: Some(info.on),
                switch_dp: None,
                version: None,
                model: Some(info.model),
                kind: Some(info.kind.as_str().to_string()),
                light: info.light,
                power: None,
                error: None,
            }
        }
        Err(e) => {
            warn!("{label}: {e}");
            DeviceStatus::failed(id, e)
        }
    }
}

/// Tuya: open an encrypted session (detecting the protocol version), switch the
/// on/off data point if asked, and read the data points back.
async fn talk_tuya(state: &AppState, dev: &Device, label: &str, set: Option<bool>) -> DeviceStatus {
    let id = dev.id.as_str();
    let key = match tuya::parse_key(&dev.key) {
        Ok(k) => k,
        Err(e) => return DeviceStatus::failed(id, e),
    };

    let lock = state.device_lock(dev.ip.trim());
    let _guard = lock.lock().await;

    let result = async {
        let preferred = tuya::Version::parse(&dev.version);
        let (mut session, mut dps) =
            tuya::connect(dev.ip.trim(), &dev.id, key, preferred, Duration::from_secs(8)).await?;
        let dp = pick_switch_dp(&dev.switch_dp, &dps);
        if let Some(on) = set {
            let dp = dp.clone().ok_or("This device has no on/off switch data point")?;
            let mut change = Map::new();
            change.insert(dp, Value::Bool(on));
            let reply = session.set(change).await?;
            dps.extend(reply);
        }
        Ok::<_, String>((session.version(), dps, dp))
    }
    .await;

    match result {
        Ok((ver, dps, dp)) => {
            if dev.version != ver.as_str() {
                info!("{label}: detected protocol version {}", ver.as_str());
                let _ = state.update(|c| {
                    if let Some(d) = c.devices.iter_mut().find(|d| d.id == dev.id) {
                        d.version = ver.as_str().to_string();
                    }
                });
            }
            let on = dp.as_ref().and_then(|k| dps.get(k)).and_then(Value::as_bool);
            if let Some(want) = set {
                info!("{label} turned {}", if want { "on" } else { "off" });
            }
            DeviceStatus {
                id: id.to_string(),
                online: true,
                on,
                switch_dp: dp,
                version: Some(ver.as_str().to_string()),
                model: None,
                kind: None,
                light: None,
                power: power_watts(&dps),
                error: None,
            }
        }
        Err(e) => {
            warn!("{label}: {e}");
            DeviceStatus::failed(id, e)
        }
    }
}

// ------------------------------------------------------------- commands

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Config {
    state.config()
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<Config, String> {
    // Add or remove the start-with-system entry first: if that fails, the
    // setting isn't saved, so it never claims something that isn't true.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    if settings.start_with_system != state.config().settings.start_with_system {
        desktop::set_autostart(&app, settings.start_with_system)?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = app;
    log_setting_changes(&state.config().settings, &settings);
    let verbose_on = settings.verbose_logging && !state.config().settings.verbose_logging;
    let cfg = state.update(|c| c.settings = settings)?;
    if verbose_on {
        log_verbose_snapshot(&cfg);
    }
    Ok(cfg)
}

/// One line per setting that changed, e.g. `Setting close_to_tray: false → true`.
fn log_setting_changes(old: &Settings, new: &Settings) {
    let (Ok(Value::Object(old)), Ok(Value::Object(new))) = (serde_json::to_value(old), serde_json::to_value(new)) else {
        return;
    };
    for (key, value) in &new {
        if old.get(key) == Some(value) {
            continue;
        }
        // Remembered for the cloud import form; not worth showing in a log someone may share.
        if key == "cloud_access_id" {
            info!("Setting {key} changed");
        } else {
            info!("Setting {key}: {} → {value}", old.get(key).unwrap_or(&Value::Null));
        }
    }
}

#[tauri::command]
fn save_device(state: State<'_, AppState>, device: Device, original_id: Option<String>) -> Result<Config, String> {
    let mut device = device;
    device.id = device.id.trim().to_string();
    device.key = device.key.trim().to_string();
    device.ip = device.ip.trim().to_string();
    device.name = device.name.trim().to_string();
    device.protocol = device.protocol.trim().to_lowercase();
    if device.id.is_empty() {
        return Err("Device ID is required".into());
    }
    if device.protocol.is_empty() {
        return Err("Choose the device's protocol".into());
    }
    if !PROTOCOLS.contains(&device.protocol.as_str()) {
        return Err(format!("Unknown protocol \"{}\"", device.protocol));
    }
    if device.is_tuya() {
        if !device.key.is_empty() {
            tuya::parse_key(&device.key)?;
        }
    } else {
        // Tuya-only fields mean nothing for other protocols; don't keep stale ones.
        device.key.clear();
        device.switch_dp.clear();
        device.version = "auto".into();
    }
    if device.version.is_empty() {
        device.version = "auto".into();
    }
    let original = original_id.unwrap_or_else(|| device.id.clone());
    let cfg = state.config();
    if device.id != original && cfg.devices.iter().any(|d| d.id == device.id) {
        return Err("Another device already uses that ID".into());
    }
    info!("Saved {}", logger::device_label(&device.id));
    state.update(|c| {
        // A changed ID is changed in the groups and rooms too, so the device stays in them.
        if device.id != original {
            let groups = c.groups.iter_mut().flat_map(|g| g.members.iter_mut());
            let rooms = c.rooms.iter_mut().flat_map(|r| r.members.iter_mut());
            for m in groups.chain(rooms) {
                if *m == original {
                    *m = device.id.clone();
                }
            }
        }
        match c.devices.iter_mut().find(|d| d.id == original) {
            Some(d) => *d = device,
            None => c.devices.push(device),
        }
    })
}

#[tauri::command]
fn remove_device(state: State<'_, AppState>, id: String) -> Result<Config, String> {
    info!("Removed {}", logger::device_label(&id));
    state.update(|c| {
        c.devices.retain(|d| d.id != id);
        // It leaves its groups; a group with nobody left goes too.
        let dropped = c.tidy_groups();
        if dropped > 0 {
            info!("Removed {dropped} group(s) that had no devices left");
        }
        // And its room (and the rooms of any group that went with it).
        c.tidy_rooms();
    })
}

/// Create a group (empty `id`) or change one. Members that aren't saved
/// devices are left out; at least one has to remain.
#[tauri::command]
fn save_group(state: State<'_, AppState>, group: Group) -> Result<Config, String> {
    let mut group = group;
    group.name = group.name.trim().to_string();
    if group.name.is_empty() {
        return Err("Give the group a name".into());
    }
    let cfg = state.config();
    let mut seen = HashSet::new();
    group.members.retain(|m| cfg.devices.iter().any(|d| &d.id == m) && seen.insert(m.clone()));
    if group.members.is_empty() {
        return Err("Pick at least one device for the group".into());
    }
    if group.id.is_empty() {
        group.id = loop {
            let id = format!("g{:08x}", rand::random::<u32>());
            if !cfg.groups.iter().any(|g| g.id == id) {
                break id;
            }
        };
    }
    info!("Saved {} ({} device(s))", logger::group_label(&group.id), group.members.len());
    state.update(|c| match c.groups.iter_mut().find(|g| g.id == group.id) {
        Some(g) => *g = group,
        None => c.groups.push(group),
    })
}

#[tauri::command]
fn remove_group(state: State<'_, AppState>, id: String) -> Result<Config, String> {
    info!("Removed {}", logger::group_label(&id));
    state.update(|c| {
        c.groups.retain(|g| g.id != id);
        c.tidy_rooms();
    })
}

/// Create a room (empty `id`) or change one. Members are group and device
/// IDs; unknown ones are left out. A room can be empty. Each member leaves
/// whatever other room it was in, since an item is in one room at most.
#[tauri::command]
fn save_room(state: State<'_, AppState>, room: Room) -> Result<Config, String> {
    let mut room = room;
    room.name = room.name.trim().to_string();
    if room.name.is_empty() {
        return Err("Give the room a name".into());
    }
    let cfg = state.config();
    let known = |m: &String| cfg.devices.iter().any(|d| &d.id == m) || cfg.groups.iter().any(|g| &g.id == m);
    let mut seen = HashSet::new();
    room.members.retain(|m| known(m) && seen.insert(m.clone()));
    if room.id.is_empty() {
        room.id = loop {
            let id = format!("r{:08x}", rand::random::<u32>());
            if !cfg.rooms.iter().any(|r| r.id == id) {
                break id;
            }
        };
    }
    let moved = cfg
        .rooms
        .iter()
        .filter(|r| r.id != room.id)
        .flat_map(|r| r.members.iter())
        .filter(|m| room.members.contains(*m))
        .count();
    info!("Saved {} ({} item(s))", logger::room_label(&room.id), room.members.len());
    if moved > 0 {
        info!("Moved {moved} item(s) into {} from other rooms", logger::room_label(&room.id));
    }
    state.update(|c| {
        for r in c.rooms.iter_mut().filter(|r| r.id != room.id) {
            r.members.retain(|m| !room.members.contains(m));
        }
        match c.rooms.iter_mut().find(|r| r.id == room.id) {
            Some(r) => *r = room,
            None => c.rooms.push(room),
        }
    })
}

/// Remove a room. Its devices and groups stay (on the Home tab).
#[tauri::command]
fn remove_room(state: State<'_, AppState>, id: String) -> Result<Config, String> {
    info!("Removed {}", logger::room_label(&id));
    state.update(|c| c.rooms.retain(|r| r.id != id))
}

/// Put a room's tiles in this order (drag to reorder on its tab). Its own
/// order, separate from the Home tab's.
#[tauri::command]
fn reorder_room(state: State<'_, AppState>, id: String, ids: Vec<String>) -> Result<Config, String> {
    info!("Reordered {}", logger::room_label(&id));
    state.update(|c| {
        if let Some(r) = c.rooms.iter_mut().find(|r| r.id == id) {
            config::reorder_by(&mut r.members, &ids, |m| m);
        }
    })
}

/// Put the devices in this order (drag to reorder on Home). The whole order
/// is sent at once, after the drop.
#[tauri::command]
fn reorder_devices(state: State<'_, AppState>, ids: Vec<String>) -> Result<Config, String> {
    info!("Reordered the devices");
    state.update(|c| config::reorder_by(&mut c.devices, &ids, |d| &d.id))
}

/// Same for the group tiles, which have their own order before the devices.
#[tauri::command]
fn reorder_groups(state: State<'_, AppState>, ids: Vec<String>) -> Result<Config, String> {
    info!("Reordered the groups");
    state.update(|c| config::reorder_by(&mut c.groups, &ids, |g| &g.id))
}

#[derive(Serialize)]
struct KasaLookup {
    id: String,
    name: String,
    model: String,
}

/// Ask a Kasa device at this IP for its ID and name, for the device editor.
#[tauri::command]
async fn kasa_lookup(state: State<'_, AppState>, ip: String) -> Result<KasaLookup, String> {
    let ip = ip.trim().to_string();
    if ip.parse::<std::net::Ipv4Addr>().is_err() {
        return Err("Enter the device's IP address first, like 10.0.0.53".into());
    }
    let lock = state.device_lock(&ip);
    let _guard = lock.lock().await;
    let info = kasa::get_info(&ip, Duration::from_secs(5)).await?;
    info!("Kasa device at {ip}: {}, {}", info.model, logger::device_label(&info.id));
    Ok(KasaLookup { id: info.id, name: info.alias, model: info.model })
}

#[tauri::command]
async fn device_status(state: State<'_, AppState>, id: String) -> Result<DeviceStatus, String> {
    Ok(talk(&state, &id, Act::Read).await)
}

#[tauri::command]
async fn set_power(state: State<'_, AppState>, id: String, on: bool) -> Result<DeviceStatus, String> {
    Ok(talk(&state, &id, Act::Power(on)).await)
}

/// Change a light's brightness, color temperature or color. Fields left out
/// stay as they are.
#[tauri::command]
async fn set_light(state: State<'_, AppState>, id: String, change: kasa::LightChange) -> Result<DeviceStatus, String> {
    Ok(talk(&state, &id, Act::Light(change)).await)
}

/// One device the scan saw. `saved` = it's already in the device list.
#[derive(Serialize)]
struct Found {
    ip: String,
    protocol: String,
    id: Option<String>,
    /// The saved name, or else the name the device reports (Kasa).
    name: Option<String>,
    /// Tuya protocol version.
    version: Option<String>,
    /// Model the device reports (Kasa).
    model: Option<String>,
    saved: bool,
}

#[derive(Serialize)]
struct ScanResult {
    found: Vec<Found>,
    updated: usize,
    config: Config,
}

#[tauri::command]
async fn scan_network(state: State<'_, AppState>) -> Result<ScanResult, String> {
    info!("Scanning the network for Tuya and Kasa devices…");
    let (bcast, mut kasa_found, mut open) = tokio::join!(
        scan::listen_broadcasts(Duration::from_secs(6)),
        scan::kasa_broadcast(Duration::from_secs(3)),
        scan::sweep_ports(&[tuya::PORT, kasa::PORT])
    );
    let open_ips = open.remove(&tuya::PORT).unwrap_or_default();
    let kasa_open = open.remove(&kasa::PORT).unwrap_or_default();
    verbose!("Port {} open on: {}", tuya::PORT, open_ips.join(", "));
    verbose!("Port {} open on: {}", kasa::PORT, kasa_open.join(", "));
    info!(
        "Tuya: heard {} discovery broadcast(s), port {} open on {} address(es)",
        bcast.len(),
        tuya::PORT,
        open_ips.len()
    );
    // Kasa replies to the broadcast are often dropped by firewalls, so ask the
    // devices with port 9999 open that didn't reply, one by one over TCP.
    let unheard: Vec<String> = kasa_open
        .iter()
        .filter(|ip| !kasa_found.values().any(|k| &k.ip == *ip))
        .cloned()
        .collect();
    let heard = kasa_found.len();
    kasa_found.extend(scan::kasa_identify(unheard).await);
    info!(
        "Kasa: {heard} answered the broadcast, port {} open on {} address(es), {} device(s) in total",
        kasa::PORT,
        kasa_open.len(),
        kasa_found.len()
    );

    let mut devices = state.config().devices;
    let mut updated = 0usize;
    let mut ip_owner: HashMap<String, String> = HashMap::new();

    // 1. Broadcasts name the device id directly.
    for (id, b) in &bcast {
        ip_owner.insert(b.ip.clone(), id.clone());
        if let Some(d) = devices.iter_mut().find(|d| &d.id == id) {
            // A Tuya broadcast with this ID proves the protocol.
            if d.protocol.is_empty() {
                d.protocol = PROTOCOL_TUYA.into();
            }
            if d.ip != b.ip {
                d.ip = b.ip.clone();
                updated += 1;
            }
            if tuya::Version::parse(&b.version).is_some() && d.version == "auto" {
                d.version = b.version.clone();
            }
        }
    }

    // 2. Devices with a missing or dead IP: try their key on unclaimed open IPs.
    let open: HashSet<&String> = open_ips.iter().collect();
    for d in &devices {
        if open.contains(&d.ip) && !ip_owner.contains_key(&d.ip) {
            ip_owner.insert(d.ip.clone(), d.id.clone());
        }
    }
    let needing: Vec<Device> = devices
        .iter()
        .filter(|d| d.is_tuya())
        .filter(|d| !ip_owner.values().any(|id| id == &d.id))
        .filter(|d| tuya::parse_key(&d.key).is_ok())
        .cloned()
        .collect();
    let candidates: Vec<String> = open_ips
        .iter()
        .filter(|ip| !ip_owner.contains_key(*ip))
        .cloned()
        .collect();

    if !needing.is_empty() && !candidates.is_empty() {
        info!(
            "Matching {} device(s) against {} unidentified address(es)",
            needing.len(),
            candidates.len()
        );
        // One task per IP (devices accept one connection at a time).
        let mut tasks = Vec::new();
        for ip in candidates.clone() {
            let needing = needing.clone();
            tasks.push(tokio::spawn(async move {
                for d in needing {
                    let key = match tuya::parse_key(&d.key) {
                        Ok(k) => k,
                        Err(_) => continue,
                    };
                    let pref = tuya::Version::parse(&d.version);
                    if let Ok((s, _)) = tuya::connect(&ip, &d.id, key, pref, Duration::from_secs(4)).await {
                        return Some((ip, d.id, s.version()));
                    }
                }
                None
            }));
        }
        for t in tasks {
            if let Ok(Some((ip, id, ver))) = t.await {
                if ip_owner.values().any(|v| v == &id) {
                    continue;
                }
                ip_owner.insert(ip.clone(), id.clone());
                if let Some(d) = devices.iter_mut().find(|d| d.id == id) {
                    d.ip = ip;
                    d.version = ver.as_str().to_string();
                    updated += 1;
                }
            }
        }
    }

    // Kasa devices say their own ID, so saved ones are matched directly.
    for k in kasa_found.values() {
        if let Some(d) = devices.iter_mut().find(|d| d.id == k.info.id) {
            // A Kasa reply with this ID proves the protocol.
            if d.protocol.is_empty() {
                d.protocol = PROTOCOL_KASA.into();
            }
            if d.ip != k.ip {
                d.ip = k.ip.clone();
                updated += 1;
            }
        }
    }

    // Report everything that looks like a Tuya device.
    let mut all_ips: Vec<String> = open_ips.clone();
    for b in bcast.values() {
        if !all_ips.contains(&b.ip) {
            all_ips.push(b.ip.clone());
        }
    }
    all_ips.sort_by_key(|ip| ip.parse::<std::net::Ipv4Addr>().map(u32::from).unwrap_or(0));
    let found = all_ips
        .into_iter()
        .map(|ip| {
            let id = ip_owner.get(&ip).cloned();
            let dev = id.as_ref().and_then(|id| devices.iter().find(|d| &d.id == id));
            let version = id
                .as_ref()
                .and_then(|id| bcast.get(id))
                .map(|b| b.version.clone())
                .or_else(|| dev.map(|d| d.version.clone()));
            Found {
                protocol: PROTOCOL_TUYA.into(),
                name: dev.map(|d| d.name.clone()),
                saved: dev.is_some(),
                id,
                version,
                model: None,
                ip,
            }
        })
        .collect::<Vec<_>>();
    let mut found = found;
    for k in kasa_found.into_values() {
        let dev = devices.iter().find(|d| d.id == k.info.id);
        let name = dev.map(|d| d.name.clone()).filter(|n| !n.is_empty()).unwrap_or(k.info.alias);
        found.push(Found {
            ip: k.ip,
            protocol: PROTOCOL_KASA.into(),
            id: Some(k.info.id),
            name: Some(name),
            version: None,
            model: Some(k.info.model),
            saved: dev.is_some(),
        });
    }
    found.sort_by_key(|f| f.ip.parse::<std::net::Ipv4Addr>().map(u32::from).unwrap_or(0));

    let config = state.update(|c| {
        for d in &devices {
            if let Some(cd) = c.devices.iter_mut().find(|x| x.id == d.id) {
                cd.ip = d.ip.clone();
                cd.version = d.version.clone();
                if cd.protocol.is_empty() {
                    cd.protocol = d.protocol.clone();
                }
            }
        }
    })?;
    info!("Scan finished: {} device(s) found, {} updated", found.len(), updated);
    Ok(ScanResult { found, updated, config })
}

#[derive(Serialize)]
struct ImportResult {
    added: usize,
    updated: usize,
    config: Config,
}

#[tauri::command]
async fn cloud_import(
    state: State<'_, AppState>,
    region: String,
    access_id: String,
    access_secret: String,
    device_id: String,
) -> Result<ImportResult, String> {
    info!("Importing devices from the Tuya cloud ({region})…");
    let list = cloud::fetch_devices(&region, &access_id, &access_secret, &device_id)
        .await
        .map_err(|e| {
            error!("Cloud import failed: {e}");
            e
        })?;
    let (mut added, mut updated) = (0, 0);
    let config = state.update(|c| {
        c.settings.cloud_region = region.clone();
        c.settings.cloud_access_id = access_id.trim().to_string();
        for cd in &list {
            match c.devices.iter_mut().find(|d| d.id == cd.id) {
                Some(d) => {
                    if d.protocol.is_empty() {
                        d.protocol = PROTOCOL_TUYA.into();
                    }
                    if d.key != cd.key || d.name.is_empty() {
                        d.key = cd.key.clone();
                        if d.name.is_empty() {
                            d.name = cd.name.clone();
                        }
                        updated += 1;
                    }
                }
                None => {
                    c.devices.push(Device {
                        id: cd.id.clone(),
                        name: cd.name.clone(),
                        protocol: PROTOCOL_TUYA.into(),
                        key: cd.key.clone(),
                        ..Device::default()
                    });
                    added += 1;
                }
            }
        }
    })?;
    info!("Cloud import: {} device(s) on the account, {added} added, {updated} updated", list.len());
    Ok(ImportResult { added, updated, config })
}

/// `shared`: Copy all and the debug report (full local IPs). Without it, the
/// Console card's view (IPs masked too). See logger.rs.
#[tauri::command]
fn get_logs(shared: Option<bool>) -> Vec<logger::LogLine> {
    logger::snapshot(shared.unwrap_or(false))
}

/// The debug report's other parts (app info, device status, config) get the
/// same masking as stored log lines: names, IDs and the home folder.
#[tauri::command]
fn mask_text(text: String) -> String {
    logger::mask(&text)
}

#[tauri::command]
fn clear_logs() {
    logger::clear();
    // First line after the wipe, so a saved log shows earlier lines were removed.
    info!("Log cleared");
}

/// Every link in the UI. On Windows and Linux it goes through desktop.rs,
/// which opens links with a clean environment inside the AppImage.
#[tauri::command]
fn open_link(app: tauri::AppHandle, url: String) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    return desktop::open_url(&app, &url);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        use tauri_plugin_opener::OpenerExt;
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("Only web links can be opened".into());
        }
        info!("Opening {url}");
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
    }
}

/// Lets the UI write to the log too (button presses, errors it shows, JS errors).
#[tauri::command]
fn log_ui(level: String, message: String) {
    let level = match level.as_str() {
        "ERROR" => "ERROR",
        "WARN" => "WARN",
        "DEBUG" => "DEBUG",
        "VERBOSE" if logger::verbose() => "VERBOSE",
        "VERBOSE" => return,
        _ => "INFO",
    };
    logger::push(level, format!("UI: {message}"));
}

/// Console → Save: writes the log to a text file where people look for
/// downloads, and returns its path. Desktop: the Downloads folder, shown in
/// the file manager. Android: the shared Download folder.
#[tauri::command]
fn save_log(app: tauri::AppHandle) -> Result<String, String> {
    let dir = log_folder(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let now = chrono::Local::now();
    let path = dir.join(format!("SmartHome-log-{}.txt", now.format("%Y-%m-%d_%H-%M-%S")));
    let header = format!(
        "TheTimeVortex SmartHome v{} on {} ({})\nSaved {}\n\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        now.format("%Y-%m-%d %H:%M:%S %:z"),
    );
    std::fs::write(&path, header + &logger::text()).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    info!("Saved the log to {}", path.display());
    #[cfg(desktop)]
    {
        use tauri_plugin_opener::OpenerExt;
        if let Err(e) = app.opener().reveal_item_in_dir(&path) {
            warn!("Couldn't show the saved log in the file manager: {e}");
        }
    }
    Ok(path.display().to_string())
}

#[cfg(desktop)]
fn log_folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| format!("Couldn't find your Downloads folder: {e}"))
}

/// Tauri's download_dir on Android is the app's private folder, which people
/// can't easily reach. The shared one is writable without a permission on
/// Android 11 and later.
#[cfg(mobile)]
fn log_folder(_app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(PathBuf::from("/storage/emulated/0/Download"))
}

/// Startup facts that explain most "works for me" differences.
fn log_environment(config_dir: &std::path::Path) {
    info!("Platform: {} {}", std::env::consts::OS, std::env::consts::ARCH);
    info!("Config folder: {}", config_dir.display());
    if let Ok(exe) = std::env::current_exe() {
        debug!("Executable: {}", exe.display());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        info!("Started with: {}", args.join(" "));
    }
    #[cfg(target_os = "linux")]
    {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| "(not set)".into());
        if let Ok(appimage) = std::env::var("APPIMAGE") {
            info!("AppImage: {appimage}");
        }
        info!(
            "Desktop: {}, session {}, GDK_BACKEND={}",
            var("XDG_CURRENT_DESKTOP"),
            var("XDG_SESSION_TYPE"),
            var("GDK_BACKEND")
        );
        debug!(
            "WEBKIT_DISABLE_DMABUF_RENDERER={}, WEBKIT_FORCE_DMABUF_RENDERER={}",
            var("WEBKIT_DISABLE_DMABUF_RENDERER"),
            var("WEBKIT_FORCE_DMABUF_RENDERER")
        );
    }
}

/// Verbose logging: what the app runs on (system.rs) and what's saved, with
/// nothing that identifies the user (names, IDs and paths are masked by the
/// logger; local keys only say whether they're set). Logged when verbose is
/// switched on and at every launch while it stays on. The UI adds only what
/// the webview itself knows (window, scale, language): `logClientInfo()`.
fn log_verbose_snapshot(cfg: &Config) {
    if !logger::verbose() {
        return;
    }
    verbose!("── Verbose snapshot ──");
    verbose!("App v{} ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    for (label, value) in system::facts() {
        verbose!("{label}: {value}");
    }
    match tauri::webview_version() {
        Ok(v) => verbose!("WebView: {v}"),
        Err(e) => verbose!("WebView version unknown: {e}"),
    }
    verbose!("Saved: {} device(s), {} group(s), {} room(s)", cfg.devices.len(), cfg.groups.len(), cfg.rooms.len());
    for d in &cfg.devices {
        let proto = if d.protocol.is_empty() { "no protocol" } else { d.protocol.as_str() };
        let ip = if d.ip.trim().is_empty() { "no IP" } else { d.ip.trim() };
        let tuya = if d.is_tuya() {
            let dp = if d.switch_dp.is_empty() { "auto" } else { d.switch_dp.as_str() };
            let key = if d.key.is_empty() { "missing" } else { "set" };
            format!(", version {}, switch DP {dp}, local key {key}", d.version)
        } else {
            String::new()
        };
        verbose!("{} ({proto}, {ip}){tuya}", logger::device_label(&d.id));
    }
    for g in &cfg.groups {
        let members: Vec<String> = g.members.iter().map(|m| logger::device_label(m)).collect();
        verbose!("{}: {}", logger::group_label(&g.id), members.join(", "));
    }
    for r in &cfg.rooms {
        let members: Vec<String> = r
            .members
            .iter()
            .map(|m| if cfg.groups.iter().any(|g| &g.id == m) { logger::group_label(m) } else { logger::device_label(m) })
            .collect();
        verbose!("{}: {}", logger::room_label(&r.id), if members.is_empty() { "(empty)".into() } else { members.join(", ") });
    }
}

/// Lists one update channel (releases or pre-releases) from GitHub.
#[tauri::command]
async fn check_updates(app: tauri::AppHandle, prerelease: bool) -> Result<updates::UpdateInfo, String> {
    updates::check(&app, prerelease).await
}

/// Downloads and installs a version from the channel. On desktop the app
/// restarts; on Android this returns once the system installer is open.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, version: String, prerelease: bool) -> Result<String, String> {
    updates::install(&app, &version, prerelease).await
}

#[tauri::command]
fn app_info(app: tauri::AppHandle, state: State<'_, AppState>) -> Value {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let tray = desktop::tray_available(&app);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let tray = { let _ = app; false };
    serde_json::json!({
        // Whether a tray icon is showing (Settings greys out the tray options without one).
        "tray": tray,
        "version": env!("CARGO_PKG_VERSION"),
        "repo": REPO,
        "config_dir": state.dir.display().to_string(),
        "platform": std::env::consts::OS,
    })
}

/* ------------------------------------------------------------ sharing */

#[derive(Serialize)]
struct ShareCode {
    code: String,
    /// QR code as SVG markup; empty if the list is too big for one QR code.
    svg: String,
    count: usize,
}

/* ------------------------------------------------------------ export / import
   Moving devices to another install with a 6-digit code: see transfer.rs. */

impl AppState {
    /// Start a new transfer, cancelling any that's still running.
    fn new_transfer(&self) -> Arc<tokio::sync::Notify> {
        let fresh = Arc::new(tokio::sync::Notify::new());
        if let Some(old) = self.transfer.lock().unwrap().replace(fresh.clone()) {
            old.notify_one();
        }
        fresh
    }
}

#[derive(Serialize)]
struct ExportStart {
    code: String,
    /// The code as a QR (SBX1:123456): always small, whatever the device count.
    svg: String,
    count: usize,
}

/// Make a new 6-digit code for an export. `export_send` then does the work.
#[tauri::command]
fn export_start(state: State<'_, AppState>) -> Result<ExportStart, String> {
    let count = state.config().devices.len();
    if count == 0 {
        return Err("There are no devices to export yet".into());
    }
    let code = transfer::new_code();
    let svg = share::qr_svg(&format!("{}{code}", transfer::QR_PREFIX))?;
    // The code itself is never logged: it's what lets the other device in.
    info!("Export: showing a 6-digit code for {count} device(s)");
    Ok(ExportStart { code, svg, count })
}

/// Find the device waiting with this code and send it the device list.
/// Returns the address it went to.
#[tauri::command]
async fn export_send(state: State<'_, AppState>, code: String) -> Result<String, String> {
    let code = transfer::parse_code(&code)?;
    let payload = share::encode(&state.config())?;
    let cancel = state.new_transfer();
    let mut targets: Vec<std::net::Ipv4Addr> = scan::lan_hosts();
    let peers = transfer::tailscale_peers().await;
    if !peers.is_empty() {
        info!("Export: also trying {} Tailscale device(s)", peers.len());
    }
    targets.extend(peers);
    targets.sort();
    targets.dedup();
    transfer::send(&code, &payload, targets, cancel).await
}

/// Whether this device can receive an import (see `transfer::listen_check`).
#[tauri::command]
fn import_check() -> transfer::ListenCheck {
    let check = transfer::listen_check();
    log_listen_check(&check);
    check
}

/// One line on whether this device can receive an import, plus the firewall
/// detail when verbose logging is on.
fn log_listen_check(check: &transfer::ListenCheck) {
    let firewall = if check.firewall.is_empty() { "none found" } else { check.firewall.as_str() };
    if check.can_listen {
        info!("Import check: this device can receive (firewall: {firewall})");
    } else {
        info!("Import check: this device can't receive yet (firewall: {firewall}): {}", check.reason);
    }
    verbose!(
        "Import check: can open the ports for one import: {}, {} optional firewall command(s) offered",
        if check.can_open_temp { "yes" } else { "no" },
        check.commands.len()
    );
}

/// Wait for the exporting device and return the share code it sent; the UI
/// then previews and imports it like a pasted code.
#[tauri::command]
async fn import_receive(state: State<'_, AppState>, code: String) -> Result<String, String> {
    let check = transfer::listen_check();
    if !check.can_listen {
        warn!("Import: refused, {}", check.reason);
        return Err(check.reason);
    }
    let code = transfer::parse_code(&code).inspect_err(|e| warn!("Import: the code entered isn't valid ({e})"))?;
    let cancel = state.new_transfer();
    let received = transfer::receive(&code, cancel).await?;
    // Check it before the UI previews it.
    match share::decode(&received) {
        Ok(p) => {
            info!("Import: the received code is valid ({} device(s), {} group(s))", p.devices.len(), p.groups.len());
            verbose!("Import: received code is {} characters", received.len());
        }
        Err(e) => {
            warn!("Import: the received code can't be read ({e})");
            return Err(e);
        }
    }
    Ok(received)
}

/// Open the firewall for one import: one password prompt, then wait until the
/// rule is in place. Returns the new check (can_listen = true) when it worked.
#[tauri::command]
async fn firewall_open_temp(state: State<'_, AppState>) -> Result<transfer::ListenCheck, String> {
    let check = transfer::listen_check();
    if check.can_listen {
        return Ok(check);
    }
    if let Some(old) = state.firewall_open.lock().unwrap().take() {
        old.close();
    }
    let mut open = transfer::open_temporarily(&check.firewall)?;
    // Up to 90 s to type the password.
    for _ in 0..180 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let now = transfer::listen_check();
        if now.can_listen {
            info!("Import: firewall ports open until this import ends");
            *state.firewall_open.lock().unwrap() = Some(open);
            return Ok(now);
        }
        if open.exited() == Some(false) {
            return Err("The firewall wasn't changed (the password prompt was cancelled or failed)".into());
        }
    }
    open.close();
    Err("Timed out waiting for the password".into())
}

/// Close ports opened by `firewall_open_temp` (no-op if none are open).
#[tauri::command]
fn firewall_close_temp(state: State<'_, AppState>) {
    if let Some(open) = state.firewall_open.lock().unwrap().take() {
        open.close();
    }
}

#[tauri::command]
fn transfer_cancel(state: State<'_, AppState>) {
    if let Some(t) = state.transfer.lock().unwrap().take() {
        t.notify_one();
    }
}

/// The share code (text + QR code) for every saved device.
#[tauri::command]
fn share_code(state: State<'_, AppState>) -> Result<ShareCode, String> {
    let cfg = state.config();
    if cfg.devices.is_empty() {
        return Err("There are no devices to share yet".into());
    }
    let code = share::encode(&cfg)?;
    let svg = share::qr_svg(&code).unwrap_or_default();
    info!("Showing a share code for {} device(s)", cfg.devices.len());
    Ok(ShareCode { code, svg, count: cfg.devices.len() })
}

/// What importing a share code would do, without saving anything.
#[tauri::command]
fn preview_share(state: State<'_, AppState>, code: String) -> Result<share::MergeResult, String> {
    let incoming = share::decode(&code).inspect_err(|e| warn!("Import check: the code can't be read ({e})"))?;
    let mut cfg = state.config();
    let r = share::merge(&mut cfg, incoming);
    info!(
        "Import check: {} new, {} updated, {} unchanged; groups: {} new, {} updated, {} unchanged, {} already here; \
         rooms: {} new, {} updated, {} unchanged, {} skipped",
        r.added,
        r.updated,
        r.unchanged,
        r.groups_added,
        r.groups_updated,
        r.groups_unchanged,
        r.groups_skipped,
        r.rooms_added,
        r.rooms_updated,
        r.rooms_unchanged,
        r.rooms_skipped
    );
    Ok(r)
}

#[derive(Serialize)]
struct ShareImport {
    config: Config,
    result: share::MergeResult,
}

/// Add/update devices from a share code. Never removes a device.
#[tauri::command]
fn import_share(state: State<'_, AppState>, code: String) -> Result<ShareImport, String> {
    let incoming = share::decode(&code)?;
    let mut result = share::MergeResult::default();
    let config = state.update(|c| result = share::merge(c, incoming))?;
    info!(
        "Imported a share code: {} added, {} updated, {} unchanged; groups: {} added, {} updated, {} unchanged, {} already here; \
         rooms: {} added, {} updated, {} unchanged, {} skipped",
        result.added,
        result.updated,
        result.unchanged,
        result.groups_added,
        result.groups_updated,
        result.groups_unchanged,
        result.groups_skipped,
        result.rooms_added,
        result.rooms_updated,
        result.rooms_unchanged,
        result.rooms_skipped
    );
    Ok(ShareImport { config, result })
}

/// The app was called Switchboard (id com.thedoctorttv.switchboard) before it was
/// renamed. Its config folder is named after the id, so on first launch after the
/// rename, copy config.json over from the old folder next to the new one.
/// Desktop only in practice: on Android each app id has its own private storage.
fn migrate_old_config(dir: &std::path::Path) -> bool {
    let new = dir.join("config.json");
    let Some(old) = dir.parent().map(|p| p.join("com.thedoctorttv.switchboard").join("config.json")) else {
        return false;
    };
    if new.exists() || !old.exists() {
        return false;
    }
    std::fs::create_dir_all(dir).is_ok() && std::fs::copy(&old, &new).is_ok()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // One running copy: opening the app again shows this window instead.
    // Must be the first plugin. A launch at login while it's already running
    // leaves the window alone.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        if args.iter().any(|a| a == desktop::AUTOSTART_ARG) {
            info!("Login started another copy; it closed and this one stays as it is");
        } else {
            info!("The app was opened again; showing this window instead of a second copy");
            desktop::show(app);
        }
    }));
    let builder = builder.plugin(tauri_plugin_opener::init());
    // The QR scanner uses the camera, which only phones have.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    // Opens Android's package installer for in-app updates.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(updates::android_plugin());
    builder
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let migrated = migrate_old_config(&dir);
            let cfg = Config::load(&dir);
            logger::sync(&cfg);
            info!("TheTimeVortex SmartHome v{} started", env!("CARGO_PKG_VERSION"));
            if migrated {
                info!("Copied your settings and devices from the old Switchboard folder");
            }
            info!(
                "Loaded {} device(s), {} group(s) and {} room(s)",
                cfg.devices.len(),
                cfg.groups.len(),
                cfg.rooms.len()
            );
            log_environment(&dir);
            log_verbose_snapshot(&cfg);
            updates::cleanup_after_update(app.handle());
            // The window starts hidden (tauri.conf.json) so "Start minimized"
            // never flashes it. Everything else shows it here.
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            let hidden = desktop::setup(app.handle(), &cfg.settings);
            #[cfg(not(any(target_os = "windows", target_os = "linux")))]
            let hidden = false;
            if hidden {
                info!("Started minimized to the tray");
            } else if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
            }
            app.manage(AppState {
                dir,
                cfg: Mutex::new(cfg),
                locks: Mutex::new(HashMap::new()),
                transfer: Mutex::new(None),
                firewall_open: Mutex::new(None),
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // "Close to the system tray": the X hides the window instead of
            // quitting. Only with a tray icon to bring it back from.
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let to_tray = app.try_state::<AppState>().is_some_and(|s| s.config().settings.close_to_tray);
                if to_tray && desktop::tray_available(app) {
                    api.prevent_close();
                    let _ = window.hide();
                    debug!("Close button: window hidden to the tray");
                } else {
                    info!("Close button: quitting");
                }
            }
            #[cfg(not(any(target_os = "windows", target_os = "linux")))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            log_ui,
            save_log,
            open_link,
            get_config,
            save_settings,
            save_device,
            remove_device,
            reorder_devices,
            reorder_groups,
            save_group,
            remove_group,
            save_room,
            remove_room,
            reorder_room,
            device_status,
            set_power,
            set_light,
            kasa_lookup,
            scan_network,
            cloud_import,
            get_logs,
            mask_text,
            clear_logs,
            check_updates,
            install_update,
            app_info,
            share_code,
            preview_share,
            import_share,
            export_start,
            export_send,
            import_check,
            import_receive,
            transfer_cancel,
            firewall_open_temp,
            firewall_close_temp,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TheTimeVortex SmartHome");
}
