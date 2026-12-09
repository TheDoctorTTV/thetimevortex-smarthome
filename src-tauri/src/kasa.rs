//! TP-Link Kasa devices over their older local protocol: JSON on TCP port 9999,
//! scrambled with a simple XOR cipher. No account or key is needed.
//!
//! Newer Kasa firmware uses an encrypted protocol (KLAP) that needs the TP-Link
//! login instead; that isn't supported here.
//!
//! Wire format over TCP: a 4-byte big-endian length, then the encrypted JSON.
//! (Over UDP, used for discovery, there's no length prefix.)

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub const PORT: u16 = 9999;
/// Replies are a few KB; anything far bigger means we're talking to something else.
const MAX_REPLY: usize = 64 * 1024;
const FIRST_KEY: u8 = 171;

/// Autokey XOR: each output byte becomes the key for the next one.
pub fn encrypt(plain: &[u8]) -> Vec<u8> {
    let mut key = FIRST_KEY;
    plain
        .iter()
        .map(|&b| {
            key ^= b;
            key
        })
        .collect()
}

/// The reverse: here each *input* byte becomes the next key. Mixing the two
/// up is the classic mistake, and it gives garbage instead of an error.
pub fn decrypt(data: &[u8]) -> Vec<u8> {
    let mut key = FIRST_KEY;
    data.iter()
        .map(|&b| {
            let plain = key ^ b;
            key = b;
            plain
        })
        .collect()
}

/// Send one request and read the reply (one connection per request).
pub async fn request(ip: &str, msg: &Value, wait: Duration) -> Result<Value, String> {
    let exchange = async {
        let mut sock = TcpStream::connect((ip, PORT))
            .await
            .map_err(|e| format!("Can't connect to {ip}:{PORT} ({e})"))?;
        let body = encrypt(msg.to_string().as_bytes());
        let mut packet = (body.len() as u32).to_be_bytes().to_vec();
        packet.extend(body);
        sock.write_all(&packet).await.map_err(|e| format!("Sending failed ({e})"))?;

        let mut len = [0u8; 4];
        sock.read_exact(&mut len).await.map_err(|e| format!("No reply ({e})"))?;
        let n = u32::from_be_bytes(len) as usize;
        if n == 0 || n > MAX_REPLY {
            return Err(format!("Unexpected reply size ({n} bytes). Is this a Kasa device?"));
        }
        let mut buf = vec![0u8; n];
        sock.read_exact(&mut buf).await.map_err(|e| format!("Reply cut short ({e})"))?;
        serde_json::from_slice(&decrypt(&buf)).map_err(|_| "The reply isn't valid. Is this a Kasa device?".to_string())
    };
    timeout(wait, exchange)
        .await
        .map_err(|_| format!("{ip} didn't answer in time"))?
}

/// The `module.method` part of a reply, if the device accepted the request.
fn result<'a>(reply: &'a Value, module: &str, method: &str) -> Result<&'a Value, String> {
    let r = reply
        .get(module)
        .and_then(|m| m.get(method))
        .ok_or("The device didn't answer that request")?;
    match r.get("err_code").and_then(Value::as_i64) {
        None | Some(0) => Ok(r),
        Some(code) => {
            let msg = r.get("err_msg").and_then(Value::as_str).unwrap_or("");
            Err(format!("The device refused the request (error {code}{}{msg})", if msg.is_empty() { "" } else { ": " }))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Smart bulbs (KL/LB series): switched through the lighting service.
    Bulb,
    /// Light strips (KL400/KL430): a different lighting service.
    Strip,
    /// Plugs and switches (HS/KP/EP series): switched with the relay.
    Plug,
}

impl Kind {
    /// Sent to the UI, which picks the tile icon from it.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Bulb => "bulb",
            Kind::Strip => "strip",
            Kind::Plug => "plug",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    /// `deviceId`: what the app stores as the device's ID.
    pub id: String,
    /// The name set in the Kasa app.
    pub alias: String,
    pub model: String,
    pub kind: Kind,
    pub on: bool,
    /// Bulbs and strips only.
    pub light: Option<Light>,
}

/// One light setting: brightness 0–100, hue 0–360, saturation 0–100, and
/// color temperature in kelvin. `color_temp` 0 means "colored" (hue and
/// saturation apply); above 0 means "white" at that temperature.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shade {
    pub brightness: u8,
    pub hue: u16,
    pub saturation: u8,
    pub color_temp: u16,
}

/// What a bulb can do and what it's set to.
#[derive(Clone, Debug, Serialize)]
pub struct Light {
    /// The current setting, or the one it comes back on with while it's off.
    pub shade: Shade,
    pub dimmable: bool,
    pub color: bool,
    pub temp: bool,
    /// Supported color temperature range, in kelvin.
    pub temp_min: u16,
    pub temp_max: u16,
    /// The 4 favourite settings saved in the Kasa app (`preferred_state`).
    pub presets: Vec<Shade>,
    /// In the bulb's own automatic mode (`mode: "circadian"`, "Auto" in the
    /// app): it sets its temperature and brightness from its clock and the
    /// location stored at Kasa setup. Any manual change ends it.
    pub circadian: bool,
}

/// Bulbs don't report their color temperature range, so it comes from the
/// model (same figures as the python-kasa project). Unknown models get the
/// most common range.
fn temp_range(model: &str) -> (u16, u16) {
    let m = model.to_uppercase();
    let table: [(&str, (u16, u16)); 8] = [
        ("KL120", (2700, 6500)),
        ("KL125", (2500, 6500)),
        ("KL130", (2500, 9000)),
        ("KL135", (2500, 6500)),
        ("KL430", (2500, 9000)),
        ("LB120", (2700, 6500)),
        ("LB130", (2500, 9000)),
        ("LB230", (2500, 9000)),
    ];
    table
        .iter()
        .find(|(prefix, _)| m.starts_with(prefix))
        .map(|(_, r)| *r)
        .unwrap_or((2500, 6500))
}

fn shade_from(v: &Value) -> Shade {
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    Shade {
        brightness: n("brightness").min(100) as u8,
        hue: n("hue").min(360) as u16,
        saturation: n("saturation").min(100) as u8,
        color_temp: n("color_temp").min(u16::MAX as u64) as u16,
    }
}

/// Read the light part of `get_sysinfo`. While a bulb is off, `light_state`
/// holds only `on_off: 0`; the setting it comes back on with is in
/// `dft_on_state`, so read that instead.
fn parse_light(s: &Value, ls: &Value, model: &str) -> Light {
    let flag = |k: &str| s.get(k).and_then(Value::as_i64) == Some(1);
    let shade = shade_from(ls.get("dft_on_state").unwrap_or(ls));
    // `mode` is next to the setting: in light_state while on, presumably in
    // dft_on_state while off; look in both.
    let mode = ls.get("mode").or_else(|| ls.get("dft_on_state").and_then(|d| d.get("mode")));
    let circadian = mode.and_then(Value::as_str) == Some("circadian");
    let (temp_min, temp_max) = temp_range(model);
    let presets = s
        .get("preferred_state")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(shade_from).collect())
        .unwrap_or_default();
    Light {
        shade,
        dimmable: flag("is_dimmable"),
        color: flag("is_color"),
        temp: flag("is_variable_color_temp"),
        temp_min,
        temp_max,
        presets,
        circadian,
    }
}

/// Read `get_sysinfo`. Bulbs have `light_state`, strips also have `length`,
/// plugs have `relay_state`. Power strips (several outlets, `children`) would
/// need each outlet addressed separately, which isn't supported yet.
pub fn parse_info(reply: &Value) -> Result<Info, String> {
    let s = result(reply, "system", "get_sysinfo")?;
    let text = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let id = text("deviceId");
    if id.is_empty() {
        return Err("The device didn't say its device ID".into());
    }
    let model = text("model");
    let mut light = None;
    let (kind, on) = if let Some(ls) = s.get("light_state") {
        let kind = if s.get("length").is_some() { Kind::Strip } else { Kind::Bulb };
        light = Some(parse_light(s, ls, &model));
        (kind, ls.get("on_off").and_then(Value::as_i64) == Some(1))
    } else if s.get("children").is_some() {
        return Err("Kasa power strips aren't supported yet".into());
    } else if let Some(r) = s.get("relay_state") {
        (Kind::Plug, r.as_i64() == Some(1))
    } else {
        return Err("This kind of Kasa device isn't supported yet".into());
    };
    Ok(Info { id, alias: text("alias"), model, kind, on, light })
}

pub async fn get_info(ip: &str, wait: Duration) -> Result<Info, String> {
    parse_info(&request(ip, &json!({"system": {"get_sysinfo": {}}}), wait).await?)
}

/// Switch a device on or off. `transition_period: 0` makes bulbs switch at
/// once instead of fading.
pub async fn set_power(ip: &str, kind: Kind, on: bool, wait: Duration) -> Result<(), String> {
    let v = on as u8;
    let (module, method, msg) = match kind {
        Kind::Bulb => (
            "smartlife.iot.smartbulb.lightingservice",
            "transition_light_state",
            json!({"on_off": v, "transition_period": 0}),
        ),
        Kind::Strip => ("smartlife.iot.lightStrip", "set_light_state", json!({"on_off": v, "transition": 0})),
        Kind::Plug => ("system", "set_relay_state", json!({"state": v})),
    };
    let reply = request(ip, &json!({ module: { method: msg } }), wait).await?;
    result(&reply, module, method).map(|_| ())
}

/// A change to a light. Only the fields that are set are sent.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LightChange {
    pub brightness: Option<u8>,
    pub hue: Option<u16>,
    pub saturation: Option<u8>,
    /// Kelvin. Setting it switches the bulb to white; setting hue or
    /// saturation without it switches to color (`color_temp: 0` is sent).
    pub color_temp: Option<u16>,
    /// Turn the bulb's automatic (circadian) mode on or off. When set, the
    /// other fields are ignored.
    pub circadian: Option<bool>,
}

impl LightChange {
    /// For the log, e.g. "brightness 50 %, white 2700 K".
    pub fn describe(&self) -> String {
        if let Some(on) = self.circadian {
            return format!("auto (circadian) {}", if on { "on" } else { "off" });
        }
        let mut parts = Vec::new();
        if let Some(b) = self.brightness {
            parts.push(format!("brightness {b} %"));
        }
        if let Some(t) = self.color_temp {
            parts.push(format!("white {t} K"));
        } else if self.hue.is_some() || self.saturation.is_some() {
            let h = self.hue.map(|h| format!("hue {h}")).unwrap_or_default();
            let sat = self.saturation.map(|v| format!("saturation {v} %")).unwrap_or_default();
            parts.push(format!("color {}", [h, sat].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")));
        }
        if parts.is_empty() { "on".into() } else { parts.join(", ") }
    }
}

/// Change brightness / color / temperature. This also turns the light on,
/// like the Kasa app does.
pub async fn set_light(ip: &str, kind: Kind, light: &Light, change: &LightChange, wait: Duration) -> Result<(), String> {
    let mut msg = Map::new();
    msg.insert("on_off".into(), json!(1));
    msg.insert("transition_period".into(), json!(300));
    if let Some(auto) = change.circadian {
        // Tested on a KL125 (fw 1.1.1): `mode: "circadian"` is accepted and
        // the bulb picks its own temperature and brightness. Any change
        // without `mode` drops it back to "normal" by itself.
        if kind != Kind::Bulb || !light.temp {
            return Err("This light has no automatic mode".into());
        }
        if auto {
            msg.insert("mode".into(), json!("circadian"));
        } else {
            // Off: stay as it looks now instead of jumping somewhere else.
            msg.insert("mode".into(), json!("normal"));
            msg.insert("brightness".into(), json!(light.shade.brightness.clamp(1, 100)));
            if light.shade.color_temp > 0 {
                msg.insert("color_temp".into(), json!(light.shade.color_temp));
            }
        }
        let (module, method) = ("smartlife.iot.smartbulb.lightingservice", "transition_light_state");
        let reply = request(ip, &json!({ module: { method: Value::Object(msg) } }), wait).await?;
        return result(&reply, module, method).map(|_| ());
    }
    if let Some(b) = change.brightness {
        if !light.dimmable {
            return Err("This light can't be dimmed".into());
        }
        // 0 % would look like off while the bulb says it's on.
        msg.insert("brightness".into(), json!(b.clamp(1, 100)));
    }
    if let Some(t) = change.color_temp {
        if !light.temp {
            return Err("This light has no adjustable white".into());
        }
        msg.insert("color_temp".into(), json!(t.clamp(light.temp_min, light.temp_max)));
    } else if change.hue.is_some() || change.saturation.is_some() {
        if !light.color {
            return Err("This light can't show colors".into());
        }
        // color_temp 0 = color mode; otherwise the bulb ignores hue and saturation.
        msg.insert("color_temp".into(), json!(0));
        msg.insert("hue".into(), json!(change.hue.unwrap_or(light.shade.hue).min(360)));
        // Coming from white, the stored saturation is usually 0, which would
        // show as white again: use full color unless a saturation was given.
        let current = if light.shade.color_temp > 0 || light.shade.saturation == 0 { 100 } else { light.shade.saturation };
        msg.insert("saturation".into(), json!(change.saturation.unwrap_or(current).min(100)));
    }
    let (module, method) = match kind {
        Kind::Bulb => ("smartlife.iot.smartbulb.lightingservice", "transition_light_state"),
        Kind::Strip => {
            // Strips name the fade "transition".
            let t = msg.remove("transition_period").unwrap_or(json!(0));
            msg.insert("transition".into(), t);
            ("smartlife.iot.lightStrip", "set_light_state")
        }
        Kind::Plug => return Err("This device isn't a light".into()),
    };
    let reply = request(ip, &json!({ module: { method: Value::Object(msg) } }), wait).await?;
    result(&reply, module, method).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_round_trip() {
        let msg = br#"{"system":{"get_sysinfo":{}}}"#;
        let enc = encrypt(msg);
        // Known first bytes of this request on the wire.
        assert_eq!(&enc[..4], &[0xd0, 0xf2, 0x81, 0xf8]);
        assert_eq!(decrypt(&enc), msg);
    }

    #[test]
    fn reads_bulb_and_plug() {
        let bulb = json!({"system": {"get_sysinfo": {"err_code": 0, "deviceId": "ABC", "alias": "Desk",
            "model": "KL125(US)", "light_state": {"on_off": 0, "dft_on_state": {"brightness": 70}}}}});
        let i = parse_info(&bulb).unwrap();
        assert_eq!((i.kind, i.on, i.id.as_str()), (Kind::Bulb, false, "ABC"));
        // Off: brightness comes from dft_on_state; range from the model.
        let l = i.light.unwrap();
        assert_eq!((l.shade.brightness, l.temp_min, l.temp_max), (70, 2500, 6500));

        let plug = json!({"system": {"get_sysinfo": {"deviceId": "P1", "relay_state": 1}}});
        let i = parse_info(&plug).unwrap();
        assert_eq!((i.kind, i.on), (Kind::Plug, true));

        let strip = json!({"system": {"get_sysinfo": {"deviceId": "S", "children": []}}});
        assert!(parse_info(&strip).is_err());

        let refused = json!({"system": {"get_sysinfo": {"err_code": -1, "err_msg": "module not support"}}});
        assert!(parse_info(&refused).unwrap_err().contains("module not support"));
    }

    #[test]
    fn reads_circadian_mode() {
        // As a KL125 (fw 1.1.1) answered after `mode: "circadian"`.
        let on = json!({"system": {"get_sysinfo": {"deviceId": "A", "model": "KL125(US)", "light_state":
            {"on_off": 1, "mode": "circadian", "hue": 0, "saturation": 0, "color_temp": 2700, "brightness": 5}}}});
        let l = parse_info(&on).unwrap().light.unwrap();
        assert!(l.circadian);
        assert_eq!((l.shade.color_temp, l.shade.brightness), (2700, 5));

        let normal = json!({"system": {"get_sysinfo": {"deviceId": "A", "light_state":
            {"on_off": 1, "mode": "normal", "color_temp": 4000, "brightness": 69}}}});
        assert!(!parse_info(&normal).unwrap().light.unwrap().circadian);

        let off = json!({"system": {"get_sysinfo": {"deviceId": "A", "light_state":
            {"on_off": 0, "dft_on_state": {"mode": "circadian", "brightness": 5}}}}});
        assert!(parse_info(&off).unwrap().light.unwrap().circadian);
    }
}
