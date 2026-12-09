//! Tuya local LAN protocol, versions 3.3, 3.4 and 3.5.
//!
//! * 3.3: 0x55AA frames with CRC32, payload AES-128-ECB encrypted with the local key.
//! * 3.4: 0x55AA frames signed with HMAC-SHA256; a session key is negotiated first.
//! * 3.5: 0x6699 frames encrypted with AES-128-GCM; session key negotiated like 3.4.

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes128;
use aes_gcm::{aead::AeadInPlace, Aes128Gcm, Nonce, Tag};
use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use rand::Rng;
use serde_json::{json, Map, Value};
use sha2::Sha256;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout, timeout_at, Instant};

pub const PORT: u16 = 6668;

const PREFIX_55AA: [u8; 4] = [0, 0, 0x55, 0xAA];
const SUFFIX_55AA: [u8; 4] = [0, 0, 0xAA, 0x55];
const PREFIX_6699: [u8; 4] = [0, 0, 0x66, 0x99];
const SUFFIX_6699: [u8; 4] = [0, 0, 0x99, 0x66];

const SESS_KEY_NEG_START: u32 = 0x03;
const SESS_KEY_NEG_RESP: u32 = 0x04;
const SESS_KEY_NEG_FINISH: u32 = 0x05;
const CONTROL: u32 = 0x07;
const HEART_BEAT: u32 = 0x09;
const DP_QUERY: u32 = 0x0a;
const CONTROL_NEW: u32 = 0x0d;
const DP_QUERY_NEW: u32 = 0x10;
const UPDATEDPS: u32 = 0x12;

const TIMED_OUT: &str = "timed out waiting for the device";
pub const UNREACHABLE: &str = "Can't reach";

pub type Key = [u8; 16];
type Dps = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    V33,
    V34,
    V35,
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "3.3" => Some(Self::V33),
            "3.4" => Some(Self::V34),
            "3.5" => Some(Self::V35),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::V33 => "3.3",
            Self::V34 => "3.4",
            Self::V35 => "3.5",
        }
    }

    /// "3.x" followed by 12 zero bytes, prepended to most commands.
    fn header(self) -> [u8; 15] {
        let mut h = [0u8; 15];
        h[..3].copy_from_slice(self.as_str().as_bytes());
        h
    }
}

pub fn parse_key(s: &str) -> Result<Key, String> {
    let b = s.trim().as_bytes();
    if b.len() != 16 {
        return Err(format!(
            "Local key must be exactly 16 characters (this one has {})",
            b.len()
        ));
    }
    let mut k = [0u8; 16];
    k.copy_from_slice(b);
    Ok(k)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- crypto

fn ecb_encrypt(key: &Key, data: &[u8], pad: bool) -> Vec<u8> {
    let cipher = Aes128::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    if pad {
        let n = 16 - buf.len() % 16;
        buf.extend(std::iter::repeat(n as u8).take(n));
    }
    for block in buf.chunks_mut(16) {
        cipher.encrypt_block(GenericArray::from_mut_slice(block));
    }
    buf
}

fn ecb_decrypt(key: &Key, data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() % 16 != 0 {
        return Err("encrypted payload has an invalid length".into());
    }
    let cipher = Aes128::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    for block in buf.chunks_mut(16) {
        cipher.decrypt_block(GenericArray::from_mut_slice(block));
    }
    // Remove PKCS#7 padding if it looks valid; leave the data alone otherwise.
    if let Some(&n) = buf.last() {
        let n = n as usize;
        if (1..=16).contains(&n) && buf[buf.len() - n..].iter().all(|&b| b as usize == n) {
            buf.truncate(buf.len() - n);
        }
    }
    Ok(buf)
}

fn gcm_encrypt(key: &Key, iv: &[u8; 12], aad: &[u8], data: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let cipher = <Aes128Gcm as KeyInit>::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    let tag = cipher
        .encrypt_in_place_detached(Nonce::from_slice(iv), aad, &mut buf)
        .expect("AES-GCM encryption cannot fail for small buffers");
    (buf, tag.into())
}

fn gcm_decrypt(key: &Key, iv: &[u8], aad: &[u8], data: &[u8], tag: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = <Aes128Gcm as KeyInit>::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    cipher
        .decrypt_in_place_detached(Nonce::from_slice(iv), aad, &mut buf, Tag::from_slice(tag))
        .map_err(|_| "could not decrypt the reply (wrong local key?)".to_string())?;
    Ok(buf)
}

pub(crate) fn hmac256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// Key used to encrypt the devices' UDP discovery broadcasts.
pub fn udp_key() -> Key {
    Md5::digest(b"yGAdlopoPVldABfn").into()
}

// ---------------------------------------------------------------- framing

fn pack_55aa(seq: u32, cmd: u32, payload: &[u8], hmac_key: Option<&Key>) -> Vec<u8> {
    let sig = if hmac_key.is_some() { 32 } else { 4 };
    let mut out = Vec::with_capacity(16 + payload.len() + sig + 4);
    out.extend_from_slice(&PREFIX_55AA);
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&cmd.to_be_bytes());
    out.extend_from_slice(&((payload.len() + sig + 4) as u32).to_be_bytes());
    out.extend_from_slice(payload);
    match hmac_key {
        Some(k) => {
            let h = hmac256(k, &out);
            out.extend_from_slice(&h);
        }
        None => {
            let c = crc32fast::hash(&out);
            out.extend_from_slice(&c.to_be_bytes());
        }
    }
    out.extend_from_slice(&SUFFIX_55AA);
    out
}

fn pack_6699(seq: u32, cmd: u32, plaintext: &[u8], key: &Key) -> Vec<u8> {
    let mut iv = [0u8; 12];
    rand::thread_rng().fill(&mut iv);
    let mut out = Vec::with_capacity(18 + 12 + plaintext.len() + 16 + 4);
    out.extend_from_slice(&PREFIX_6699);
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&cmd.to_be_bytes());
    out.extend_from_slice(&((12 + plaintext.len() + 16) as u32).to_be_bytes());
    let (ct, tag) = gcm_encrypt(key, &iv, &out[4..18], plaintext);
    out.extend_from_slice(&iv);
    out.extend_from_slice(&ct);
    out.extend_from_slice(&tag);
    out.extend_from_slice(&SUFFIX_6699);
    out
}

pub struct Frame {
    pub cmd: u32,
    pub data: Vec<u8>,
}

pub enum Parsed {
    /// Not enough bytes yet.
    Need,
    /// Discard this many bytes of junk.
    Skip(usize),
    Frame(Frame, usize),
    /// A whole frame of this length was read but could not be decoded.
    Bad(usize, String),
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Device-to-client payloads usually start with a 4-byte return code.
fn strip_retcode(b: &[u8]) -> &[u8] {
    if b.len() >= 4 && b[0] == 0 && b[1] == 0 && b[2] == 0 {
        &b[4..]
    } else {
        b
    }
}

fn strip_version_header(b: &[u8]) -> &[u8] {
    if b.len() >= 15 && b[0] == b'3' && b[1] == b'.' && b[2].is_ascii_digit() {
        &b[15..]
    } else {
        b
    }
}

fn decode_55aa_body(body: &[u8], key: &Key) -> Result<Vec<u8>, String> {
    // 3.3 puts the version header outside the encryption, 3.4 inside it.
    let b = strip_version_header(strip_retcode(body));
    if b.is_empty() {
        return Ok(Vec::new());
    }
    if b[0] == b'{' || b.len() % 16 != 0 {
        return Ok(b.to_vec()); // plaintext (3.1 broadcasts, error strings)
    }
    let pt = ecb_decrypt(key, b)?;
    Ok(strip_version_header(&pt).to_vec())
}

fn find_prefix(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == PREFIX_55AA || w == PREFIX_6699)
}

/// Parse one frame from the front of `buf`. `hmac` = 55AA frames carry a
/// 32-byte HMAC (protocol 3.4) instead of a CRC32.
pub fn parse_frame(buf: &[u8], key: &Key, hmac: bool) -> Parsed {
    match find_prefix(buf) {
        None if buf.len() > 3 => return Parsed::Skip(buf.len() - 3),
        None => return Parsed::Need,
        Some(p) if p > 0 => return Parsed::Skip(p),
        Some(_) => {}
    }

    if buf[..4] == PREFIX_55AA {
        if buf.len() < 16 {
            return Parsed::Need;
        }
        let len = be32(&buf[12..16]) as usize;
        if len > 1 << 16 {
            return Parsed::Skip(4);
        }
        let total = 16 + len;
        if buf.len() < total {
            return Parsed::Need;
        }
        let sig = if hmac { 32 } else { 4 };
        if len < sig + 4 {
            return Parsed::Bad(total, "frame too short".into());
        }
        let cmd = be32(&buf[8..12]);
        match decode_55aa_body(&buf[16..total - sig - 4], key) {
            Ok(data) => Parsed::Frame(Frame { cmd, data }, total),
            Err(e) => Parsed::Bad(total, e),
        }
    } else {
        if buf.len() < 18 {
            return Parsed::Need;
        }
        let len = be32(&buf[14..18]) as usize;
        if len > 1 << 16 {
            return Parsed::Skip(4);
        }
        let total = 18 + len + 4;
        if buf.len() < total {
            return Parsed::Need;
        }
        if len < 28 {
            return Parsed::Bad(total, "frame too short".into());
        }
        let cmd = be32(&buf[10..14]);
        let end = 18 + len;
        match gcm_decrypt(key, &buf[18..30], &buf[4..18], &buf[30..end - 16], &buf[end - 16..end]) {
            Ok(pt) => {
                let data = strip_version_header(strip_retcode(&pt)).to_vec();
                Parsed::Frame(Frame { cmd, data }, total)
            }
            Err(e) => Parsed::Bad(total, e),
        }
    }
}

/// Decode a UDP discovery broadcast (ports 6666, 6667, 7000) into its JSON.
pub fn decode_broadcast(data: &[u8]) -> Option<Value> {
    let key = udp_key();
    let mut buf = data;
    loop {
        match parse_frame(buf, &key, false) {
            Parsed::Frame(f, _) => return serde_json::from_slice(&f.data).ok(),
            Parsed::Skip(n) => buf = &buf[n..],
            _ => return None,
        }
    }
}

fn extract_dps(v: &Value) -> Option<Dps> {
    v.get("dps")
        .or_else(|| v.get("data").and_then(|d| d.get("dps")))
        .and_then(|d| d.as_object())
        .cloned()
}

// ---------------------------------------------------------------- session

pub struct Session {
    stream: TcpStream,
    ver: Version,
    id: String,
    local_key: Key,
    /// Local key for 3.3; negotiated session key for 3.4/3.5.
    key: Key,
    seq: u32,
    buf: Vec<u8>,
}

impl Session {
    pub async fn open(ip: &str, id: &str, local_key: Key, ver: Version) -> Result<Self, String> {
        let addr = format!("{ip}:{PORT}");
        let stream = match timeout(Duration::from_secs(3), TcpStream::connect(&addr)).await {
            Err(_) => return Err(format!("{UNREACHABLE} {ip} (connection timed out)")),
            Ok(Err(e)) => return Err(format!("{UNREACHABLE} {ip} ({e})")),
            Ok(Ok(s)) => s,
        };
        let _ = stream.set_nodelay(true);
        let mut s = Session {
            stream,
            ver,
            id: id.to_string(),
            local_key,
            key: local_key,
            seq: 0,
            buf: Vec::new(),
        };
        if ver != Version::V33 {
            s.negotiate().await?;
        }
        Ok(s)
    }

    async fn send(&mut self, cmd: u32, data: &[u8]) -> Result<(), String> {
        self.seq = self.seq.wrapping_add(1);
        let needs_header = !matches!(
            cmd,
            DP_QUERY
                | DP_QUERY_NEW
                | UPDATEDPS
                | HEART_BEAT
                | SESS_KEY_NEG_START
                | SESS_KEY_NEG_RESP
                | SESS_KEY_NEG_FINISH
        );
        let frame = match self.ver {
            Version::V33 => {
                let mut p = Vec::new();
                if needs_header {
                    p.extend_from_slice(&self.ver.header());
                }
                p.extend(ecb_encrypt(&self.key, data, true));
                pack_55aa(self.seq, cmd, &p, None)
            }
            Version::V34 | Version::V35 => {
                let mut p = Vec::new();
                if needs_header {
                    p.extend_from_slice(&self.ver.header());
                }
                p.extend_from_slice(data);
                if self.ver == Version::V34 {
                    let enc = ecb_encrypt(&self.key, &p, true);
                    pack_55aa(self.seq, cmd, &enc, Some(&self.key))
                } else {
                    pack_6699(self.seq, cmd, &p, &self.key)
                }
            }
        };
        match timeout(Duration::from_secs(3), self.stream.write_all(&frame)).await {
            Err(_) => Err("timed out sending to the device".into()),
            Ok(Err(e)) => Err(format!("send failed: {e}")),
            Ok(Ok(())) => Ok(()),
        }
    }

    async fn recv(&mut self, deadline: Instant) -> Result<Frame, String> {
        let hmac = self.ver == Version::V34;
        loop {
            match parse_frame(&self.buf, &self.key, hmac) {
                Parsed::Frame(f, n) => {
                    self.buf.drain(..n);
                    return Ok(f);
                }
                Parsed::Skip(n) => {
                    self.buf.drain(..n);
                    continue;
                }
                Parsed::Bad(n, e) => {
                    self.buf.drain(..n);
                    return Err(e);
                }
                Parsed::Need => {}
            }
            let mut tmp = [0u8; 4096];
            match timeout_at(deadline, self.stream.read(&mut tmp)).await {
                Err(_) => return Err(TIMED_OUT.into()),
                Ok(Err(e)) => return Err(format!("read failed: {e}")),
                Ok(Ok(0)) => return Err("the device closed the connection".into()),
                Ok(Ok(n)) => self.buf.extend_from_slice(&tmp[..n]),
            }
        }
    }

    async fn negotiate(&mut self) -> Result<(), String> {
        let mut local_nonce = [0u8; 16];
        for b in local_nonce.iter_mut() {
            *b = rand::thread_rng().sample(rand::distributions::Alphanumeric);
        }
        self.send(SESS_KEY_NEG_START, &local_nonce).await?;

        let deadline = Instant::now() + Duration::from_secs(4);
        let resp = loop {
            let f = self
                .recv(deadline)
                .await
                .map_err(|e| format!("key exchange failed: {e}"))?;
            if f.cmd == SESS_KEY_NEG_RESP {
                break f;
            }
        };
        if resp.data.len() < 48 {
            return Err("unexpected key exchange reply (wrong version or local key?)".into());
        }
        let mut remote_nonce = [0u8; 16];
        remote_nonce.copy_from_slice(&resp.data[..16]);
        if resp.data[16..48] != hmac256(&self.local_key, &local_nonce) {
            return Err("the local key is incorrect".into());
        }
        self.send(SESS_KEY_NEG_FINISH, &hmac256(&self.local_key, &remote_nonce))
            .await?;

        let mut x = [0u8; 16];
        for i in 0..16 {
            x[i] = local_nonce[i] ^ remote_nonce[i];
        }
        let session = match self.ver {
            Version::V34 => ecb_encrypt(&self.local_key, &x, false),
            _ => {
                let mut iv = [0u8; 12];
                iv.copy_from_slice(&local_nonce[..12]);
                gcm_encrypt(&self.local_key, &iv, &[], &x).0
            }
        };
        self.key.copy_from_slice(&session[..16]);
        Ok(())
    }

    /// Wait for a message that carries data points. Ok(None) on timeout.
    async fn wait_dps(&mut self, dur: Duration) -> Result<Option<Dps>, String> {
        let deadline = Instant::now() + dur;
        loop {
            let f = match self.recv(deadline).await {
                Ok(f) => f,
                Err(e) if e == TIMED_OUT => return Ok(None),
                Err(e) => return Err(e),
            };
            if f.data.is_empty() {
                continue; // plain acknowledgement
            }
            match serde_json::from_slice::<Value>(&f.data) {
                Ok(v) => {
                    if let Some(d) = extract_dps(&v) {
                        return Ok(Some(d));
                    }
                }
                Err(_) => {
                    let text = String::from_utf8_lossy(&f.data);
                    let printable = text.chars().all(|c| !c.is_control() || c == '\n');
                    return Err(if printable && text.len() < 200 {
                        format!("device replied: {text}")
                    } else {
                        "could not decrypt the reply (wrong local key or protocol version?)".into()
                    });
                }
            }
        }
    }

    pub fn version(&self) -> Version {
        self.ver
    }

    pub async fn query(&mut self) -> Result<Dps, String> {
        match self.ver {
            Version::V33 => {
                let j = json!({
                    "gwId": self.id, "devId": self.id, "uid": self.id,
                    "t": now_secs().to_string(),
                });
                self.send(DP_QUERY, j.to_string().as_bytes()).await?;
            }
            _ => self.send(DP_QUERY_NEW, b"{}").await?,
        }
        self.wait_dps(Duration::from_secs(5))
            .await?
            .ok_or_else(|| "the device did not report its status".to_string())
    }

    /// Set data points. Returns the data points the device reported back.
    pub async fn set(&mut self, dps: Dps) -> Result<Dps, String> {
        match self.ver {
            Version::V33 => {
                let j = json!({
                    "devId": self.id, "uid": self.id,
                    "t": now_secs().to_string(), "dps": dps,
                });
                self.send(CONTROL, j.to_string().as_bytes()).await?;
            }
            _ => {
                let j = json!({ "protocol": 5, "t": now_secs(), "data": { "dps": dps } });
                self.send(CONTROL_NEW, j.to_string().as_bytes()).await?;
            }
        }
        match self.wait_dps(Duration::from_secs(3)).await? {
            Some(d) => Ok(d),
            None => self.query().await,
        }
    }
}

/// Connect and query a device, trying each protocol version (preferred one
/// first) until one works. Returns the open session and the data points.
pub async fn connect(
    ip: &str,
    id: &str,
    key: Key,
    preferred: Option<Version>,
    per_try: Duration,
) -> Result<(Session, Dps), String> {
    let mut order = vec![Version::V33, Version::V34, Version::V35];
    if let Some(p) = preferred {
        order.retain(|v| *v != p);
        order.insert(0, p);
    }
    let mut errors = Vec::new();
    for v in order {
        let attempt = async {
            let mut s = Session::open(ip, id, key, v).await?;
            let dps = s.query().await?;
            Ok::<_, String>((s, dps))
        };
        match timeout(per_try, attempt).await {
            Ok(Ok(r)) => return Ok(r),
            Ok(Err(e)) if e.starts_with(UNREACHABLE) => return Err(e),
            Ok(Err(e)) => errors.push(format!("v{}: {e}", v.as_str())),
            Err(_) => errors.push(format!("v{}: timed out", v.as_str())),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Err(errors.join("; "))
}
