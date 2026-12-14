//! Moving the device list to another install with a 6-digit code.
//!
//! Export shows a code (and the same code as a QR). Import takes the code.
//! Then the two devices connect directly over the local network or Tailscale;
//! nothing goes through any server.
//!
//! **Who listens.** The importing side listens (ports 47820–47824) and the
//! exporting side connects out to it. Outgoing connections pass through
//! firewalls, so a PC can always export. Importing on a Linux PC with a
//! firewall is refused (see `listen_check`), because nothing could reach it.
//!
//! **Why 6 digits are enough.** The code is never used as a key itself: one
//! million codes could be tried in a second against a recorded transfer.
//! Instead both sides run SPAKE2, a password-authenticated key exchange:
//! each sends one 33-byte message, and both end up with the same strong
//! 32-byte key only if they used the same code. Someone recording the traffic
//! can't test codes afterwards, and someone pretending to be the other device
//! gets one guess per attempt. Import stops at the first wrong code (a typo is
//! fixed by entering it again); Export gives up after 3.
//!
//! **Wire format** (TCP, each message = 4-byte big-endian length + bytes):
//! 1. exporter → importer: `SBX1` + SPAKE2 message
//! 2. importer → exporter: `SBX1` + SPAKE2 message
//! 3. exporter → importer: the share code (`SB1:…`), AES-256-GCM encrypted
//! 4. importer → exporter: `ok`, AES-256-GCM encrypted (proves the importer
//!    had the right code; a wrong code can't decrypt step 3 and just closes)
//!
//! Every transfer gets a fresh key, and each direction encrypts exactly one
//! message, so the two fixed nonces are never reused with the same key.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::Rng;
use serde::Serialize;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, Semaphore};
use tokio::time::timeout;

pub const PORT_FIRST: u16 = 47820;
pub const PORT_LAST: u16 = 47824;
/// How long an Export or Import stays open.
pub const LIFETIME: Duration = Duration::from_secs(120);
/// What a scanned QR code holds: this prefix and the 6 digits.
pub const QR_PREFIX: &str = "SBX1:";
pub const CANCELLED: &str = "Cancelled";

const MAX_WRONG: u32 = 3;
const MAGIC: &[u8] = b"SBX1";
const IDENTITY: &[u8] = b"thetimevortex-smarthome-transfer-v1";
/// The device list is a few KB; refuse anything absurd.
const MAX_FRAME: usize = 1 << 20;
/// Each read or write in a session must finish within this.
const STEP: Duration = Duration::from_secs(8);
const NONCE_DATA: [u8; 12] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const NONCE_ACK: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// A fresh random 6-digit code, e.g. "042917".
pub fn new_code() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32))
}

/// Accept "123456", "123 456" or a scanned "SBX1:123456".
pub fn parse_code(input: &str) -> Result<String, String> {
    let s = input.trim();
    let s = s.strip_prefix(QR_PREFIX).unwrap_or(s);
    let digits: String = s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_digit()) {
        Ok(digits)
    } else {
        Err("Enter the 6-digit code shown on the exporting device".into())
    }
}

// ------------------------------------------------------------- framing

async fn write_frame(s: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    let mut packet = (data.len() as u32).to_be_bytes().to_vec();
    packet.extend_from_slice(data);
    timeout(STEP, s.write_all(&packet))
        .await
        .map_err(|_| "timed out sending".to_string())?
        .map_err(|e| e.to_string())
}

async fn read_frame(s: &mut TcpStream) -> Result<Vec<u8>, String> {
    let read = async {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).await.map_err(|e| e.to_string())?;
        let n = u32::from_be_bytes(len) as usize;
        if n > MAX_FRAME {
            return Err(format!("message too big ({n} bytes)"));
        }
        let mut buf = vec![0u8; n];
        s.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
        Ok(buf)
    };
    timeout(STEP, read).await.map_err(|_| "timed out waiting".to_string())?
}

/// Why one connection didn't work out.
enum Fail {
    /// Not the other half of a transfer (a port scan, another program, a
    /// dropped connection). Doesn't count as a guess. The text is only for
    /// reading in a debugger.
    NotOurs(#[allow(dead_code)] String),
    /// The handshake ran but the codes didn't match.
    WrongCode,
}

fn start(code: &str) -> (Spake2<Ed25519Group>, Vec<u8>) {
    Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &Identity::new(IDENTITY))
}

fn hello(msg: &[u8]) -> Vec<u8> {
    [MAGIC, msg].concat()
}

fn cipher(key: &[u8]) -> Result<Aes256Gcm, Fail> {
    Aes256Gcm::new_from_slice(key).map_err(|_| Fail::NotOurs("bad key length".into()))
}

/// Exporter side of one connection: handshake, send the data, wait for the ack.
async fn send_on(mut s: TcpStream, code: &str, payload: &[u8]) -> Result<(), Fail> {
    let (state, msg) = start(code);
    write_frame(&mut s, &hello(&msg)).await.map_err(Fail::NotOurs)?;
    let reply = read_frame(&mut s).await.map_err(Fail::NotOurs)?;
    let theirs = reply.strip_prefix(MAGIC).ok_or_else(|| Fail::NotOurs("not a SmartHome import".into()))?;
    let key = state.finish(theirs).map_err(|_| Fail::NotOurs("bad handshake message".into()))?;
    let c = cipher(&key)?;
    let sealed = c
        .encrypt(Nonce::from_slice(&NONCE_DATA), payload)
        .map_err(|_| Fail::NotOurs("encryption failed".into()))?;
    write_frame(&mut s, &sealed).await.map_err(Fail::NotOurs)?;
    // A wrong code shows up here: the importer can't decrypt, so no valid ack.
    let ack = read_frame(&mut s).await.map_err(|_| Fail::WrongCode)?;
    c.decrypt(Nonce::from_slice(&NONCE_ACK), ack.as_ref()).map_err(|_| Fail::WrongCode)?;
    Ok(())
}

/// Importer side of one connection: handshake, decrypt the data, send the ack.
async fn receive_on(mut s: TcpStream, code: &str) -> Result<Vec<u8>, Fail> {
    let first = read_frame(&mut s).await.map_err(Fail::NotOurs)?;
    let theirs = first.strip_prefix(MAGIC).ok_or_else(|| Fail::NotOurs("not a SmartHome export".into()))?;
    let (state, msg) = start(code);
    write_frame(&mut s, &hello(&msg)).await.map_err(Fail::NotOurs)?;
    let key = state.finish(theirs).map_err(|_| Fail::NotOurs("bad handshake message".into()))?;
    let c = cipher(&key)?;
    let sealed = read_frame(&mut s).await.map_err(Fail::NotOurs)?;
    let data = c.decrypt(Nonce::from_slice(&NONCE_DATA), sealed.as_ref()).map_err(|_| Fail::WrongCode)?;
    if let Ok(ack) = c.encrypt(Nonce::from_slice(&NONCE_ACK), b"ok".as_ref()) {
        let _ = write_frame(&mut s, &ack).await;
    }
    Ok(data)
}

// ------------------------------------------------------------- import (listen)

async fn bind() -> Result<(TcpListener, u16), String> {
    for port in PORT_FIRST..=PORT_LAST {
        // 0.0.0.0 = every network (Wi-Fi and Tailscale), not just one.
        if let Ok(l) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
            return Ok((l, port));
        }
    }
    Err(format!("Ports {PORT_FIRST}–{PORT_LAST} are all in use by other programs, so this device can't wait for an export."))
}

/// Wait for an exporter, for up to `LIFETIME`. Returns the share code it sent.
pub async fn receive(code: &str, cancel: Arc<Notify>) -> Result<String, String> {
    let (listener, port) = bind().await?;
    crate::info!("Import: waiting for the other device on port {port}");
    let work = async {
        loop {
            let (sock, from) = match listener.accept().await {
                Ok(x) => x,
                Err(e) => {
                    crate::warn!("Import: connection failed ({e})");
                    continue;
                }
            };
            match receive_on(sock, code).await {
                Ok(data) => {
                    crate::info!("Import: received the device list from {}", from.ip());
                    return String::from_utf8(data).map_err(|_| "The other device sent something unreadable".to_string());
                }
                Err(Fail::NotOurs(_)) => {}
                // Stop at once: usually a typo, and it leaves a guesser one try.
                Err(Fail::WrongCode) => {
                    crate::warn!("Import: {} used a different code", from.ip());
                    return Err("The code didn't match the one on the exporting device. Check it and press Start again.".to_string());
                }
            }
        }
    };
    tokio::select! {
        r = timeout(LIFETIME, work) => r.unwrap_or_else(|_| {
            crate::info!("Import: timed out, nothing arrived within {} s", LIFETIME.as_secs());
            Err("Nothing arrived within 2 minutes. Start Export on the other device and try again.".into())
        }),
        _ = cancel.notified() => {
            crate::info!("Import: cancelled");
            Err(CANCELLED.into())
        }
    }
}

// ------------------------------------------------------------- export (connect out)

/// Your other devices on Tailscale, if the Tailscale command-line tool is
/// installed (desktop). Lets an export find an importer that isn't on the same
/// Wi-Fi. Without Tailscale this is empty and only the local network is searched.
pub async fn tailscale_peers() -> Vec<Ipv4Addr> {
    #[cfg(target_os = "android")]
    {
        Vec::new()
    }
    #[cfg(not(target_os = "android"))]
    {
        tokio::task::spawn_blocking(|| {
            let candidates: &[&str] = if cfg!(windows) {
                &["tailscale", r"C:\Program Files\Tailscale\tailscale.exe"]
            } else {
                &["tailscale"]
            };
            for exe in candidates {
                let mut cmd = std::process::Command::new(exe);
                cmd.args(["status", "--json"]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash
                }
                let Ok(out) = cmd.output() else { continue };
                if !out.status.success() {
                    continue;
                }
                return parse_tailscale_peers(&out.stdout);
            }
            Vec::new()
        })
        .await
        .unwrap_or_default()
    }
}

/// The first IPv4 address of every peer in `tailscale status --json`.
pub fn parse_tailscale_peers(json: &[u8]) -> Vec<Ipv4Addr> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return Vec::new() };
    let Some(peers) = v.get("Peer").and_then(|p| p.as_object()) else { return Vec::new() };
    peers
        .values()
        .filter_map(|p| {
            p.get("TailscaleIPs")?
                .as_array()?
                .iter()
                .find_map(|ip| ip.as_str()?.parse::<Ipv4Addr>().ok())
        })
        .collect()
}

/// Connect to every target on every import port at once; keep the
/// connections that open. Most addresses have nothing there and time out.
async fn find_listeners(targets: &[Ipv4Addr]) -> Vec<(SocketAddr, TcpStream)> {
    let sem = Arc::new(Semaphore::new(384));
    let mut tasks = Vec::new();
    for &ip in targets {
        for port in PORT_FIRST..=PORT_LAST {
            let sem = sem.clone();
            tasks.push(tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.ok()?;
                let addr = SocketAddr::new(IpAddr::V4(ip), port);
                match timeout(Duration::from_millis(300), TcpStream::connect(addr)).await {
                    Ok(Ok(s)) => Some((addr, s)),
                    _ => None,
                }
            }));
        }
    }
    let mut open = Vec::new();
    for t in tasks {
        if let Ok(Some(x)) = t.await {
            open.push(x);
        }
    }
    open
}

/// Search for the importer and send it `payload`, for up to `LIFETIME`.
/// `targets` = addresses to search (local network + Tailscale peers).
/// Returns the importer's address.
pub async fn send(code: &str, payload: &str, targets: Vec<Ipv4Addr>, cancel: Arc<Notify>) -> Result<String, String> {
    crate::info!("Export: searching {} address(es) for the importing device", targets.len());
    let work = async {
        let mut wrong = 0;
        loop {
            for (addr, stream) in find_listeners(&targets).await {
                match send_on(stream, code, payload.as_bytes()).await {
                    Ok(()) => {
                        crate::info!("Export: sent the device list to {}", addr.ip());
                        return Ok(addr.ip().to_string());
                    }
                    Err(Fail::NotOurs(_)) => {}
                    Err(Fail::WrongCode) => {
                        wrong += 1;
                        crate::warn!("Export: {addr} answered with a different code ({wrong} of {MAX_WRONG})");
                        if wrong >= MAX_WRONG {
                            return Err("Stopped after 3 attempts with a different code. Check the code typed on the importing device, and export again.".to_string());
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    tokio::select! {
        r = timeout(LIFETIME, work) => r.unwrap_or_else(|_| {
            crate::info!("Export: timed out, no device was waiting within {} s", LIFETIME.as_secs());
            Err("No device was waiting with this code within 2 minutes. On the other device, open Import and enter the code, then try again.".into())
        }),
        _ = cancel.notified() => {
            crate::info!("Export: cancelled");
            Err(CANCELLED.into())
        }
    }
}

// ------------------------------------------------------------- can this device listen?

#[derive(Clone, Debug, Serialize)]
pub struct FirewallCommand {
    pub label: String,
    pub command: String,
}

/// Whether Import can work here, and if not, why and what would change it.
#[derive(Clone, Debug, Serialize)]
pub struct ListenCheck {
    pub can_listen: bool,
    /// "ufw", "firewalld" or empty.
    pub firewall: String,
    pub reason: String,
    /// Optional, not recommended: commands that would allow the ports.
    pub commands: Vec<FirewallCommand>,
    /// The app can open the ports for this one import (`open_temporarily`).
    pub can_open_temp: bool,
}

pub fn listen_check() -> ListenCheck {
    #[cfg(target_os = "linux")]
    if let Some(check) = linux::check() {
        return check;
    }
    ListenCheck {
        can_listen: true,
        firewall: String::new(),
        reason: String::new(),
        commands: Vec::new(),
        can_open_temp: false,
    }
}

// ------------------------------------------------------------- opening the firewall for one import

/// Ports opened for one import (Linux). One password prompt (`pkexec`); the
/// ports close again by themselves.
///
/// ufw has no timed rules, so a small root script adds the rule, waits until
/// `done` exists (the app creates it when the import ends) or the lifetime
/// runs out, and then deletes the rule. Because the script does the cleanup,
/// the ports close even if the app crashes, and the password is only needed
/// once. firewalld can time out rules itself (`--timeout`).
pub struct TempOpen {
    child: std::process::Child,
    done: Option<std::path::PathBuf>,
}

impl TempOpen {
    /// `Some(success)` once the `pkexec` process has ended.
    pub fn exited(&mut self) -> Option<bool> {
        self.child.try_wait().ok().flatten().map(|s| s.success())
    }

    /// Close the ports now (ufw). firewalld's rule just runs out.
    pub fn close(mut self) {
        if let Some(done) = self.done.take() {
            let _ = std::fs::write(&done, b"");
            crate::info!("Import: closing the firewall ports again");
            // The script checks once a second; tidy up after it.
            std::thread::spawn(move || {
                let _ = self.child.wait();
                let _ = std::fs::remove_file(&done);
            });
        }
    }
}

pub fn open_temporarily(firewall: &str) -> Result<TempOpen, String> {
    #[cfg(target_os = "linux")]
    {
        linux::open_temporarily(firewall)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = firewall;
        Err("Opening the firewall is only done on Linux".into())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    //! Linux firewalls are read without root: ufw from its config files,
    //! firewalld through `firewall-cmd`. Anything else (raw nftables or
    //! iptables rules) can't be read without root, so it isn't detected.

    use super::{FirewallCommand, ListenCheck, TempOpen, LIFETIME, PORT_FIRST, PORT_LAST};
    use std::process::Command;

    fn has_pkexec() -> bool {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|dir| dir.join("pkexec").is_file()))
            .unwrap_or(false)
    }

    /// See `TempOpen`. Asks for the password through the desktop's polkit dialog.
    pub fn open_temporarily(firewall: &str) -> Result<TempOpen, String> {
        if !has_pkexec() {
            return Err("pkexec isn't installed, so the app can't ask for your password".into());
        }
        // A little longer than an import can take, so the ports never outlive it by much.
        let secs = LIFETIME.as_secs() + 15;
        match firewall {
            "ufw" => {
                let done = std::env::temp_dir().join(format!(
                    "smarthome-import-{}-{}.done",
                    std::process::id(),
                    rand::random::<u32>()
                ));
                let _ = std::fs::remove_file(&done);
                let rule = format!("allow proto tcp to any port {PORT_FIRST}:{PORT_LAST}");
                // $1 = the "done" file. Runs as root; deletes its own rule at the end.
                let script = format!(
                    "ufw {rule} >/dev/null || exit 1\n\
                     i=0\n\
                     while [ ! -e \"$1\" ] && [ \"$i\" -lt {secs} ]; do sleep 1; i=$((i+1)); done\n\
                     ufw delete {rule} >/dev/null\n"
                );
                let child = Command::new("pkexec")
                    .arg("/bin/sh")
                    .arg("-c")
                    .arg(script)
                    .arg("sh")
                    .arg(&done)
                    .spawn()
                    .map_err(|e| format!("Couldn't ask for your password ({e})"))?;
                crate::info!("Import: asking for the password to open ports {PORT_FIRST}–{PORT_LAST} (ufw)");
                Ok(TempOpen { child, done: Some(done) })
            }
            "firewalld" => {
                let child = Command::new("pkexec")
                    .arg("firewall-cmd")
                    .arg(format!("--add-port={PORT_FIRST}-{PORT_LAST}/tcp"))
                    .arg(format!("--timeout={secs}s"))
                    .spawn()
                    .map_err(|e| format!("Couldn't ask for your password ({e})"))?;
                crate::info!("Import: asking for the password to open ports {PORT_FIRST}–{PORT_LAST} (firewalld, {secs} s)");
                Ok(TempOpen { child, done: None })
            }
            other => Err(format!("Can't open the {other} firewall from the app")),
        }
    }

    pub fn check() -> Option<ListenCheck> {
        ufw().or_else(firewalld)
    }

    fn read(path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn ufw() -> Option<ListenCheck> {
        let conf = read("/etc/ufw/ufw.conf")?;
        if !conf.lines().any(|l| l.trim().eq_ignore_ascii_case("ENABLED=yes")) {
            return None;
        }
        let policy = read("/etc/default/ufw")
            .and_then(|t| {
                t.lines().find_map(|l| {
                    l.trim().strip_prefix("DEFAULT_INPUT_POLICY=").map(|v| v.trim_matches('"').to_uppercase())
                })
            })
            .unwrap_or_else(|| "DROP".into());
        if policy == "ACCEPT" {
            return None;
        }
        let allowed = ["/etc/ufw/user.rules", "/etc/ufw/user6.rules"]
            .iter()
            .filter_map(|p| read(p))
            .any(|t| t.lines().any(allows_import_port));
        let range = format!("{PORT_FIRST}:{PORT_LAST}");
        Some(result(
            "ufw",
            allowed,
            vec![
                FirewallCommand {
                    label: "Allow only over Tailscale".into(),
                    command: format!("sudo ufw allow in on tailscale0 proto tcp to any port {range} comment 'SmartHome import'"),
                },
                FirewallCommand {
                    label: "Allow on every network".into(),
                    command: format!("sudo ufw allow proto tcp to any port {range} comment 'SmartHome import'"),
                },
                FirewallCommand {
                    label: "Undo (remove the rule again)".into(),
                    command: format!("sudo ufw delete allow proto tcp to any port {range}"),
                },
            ],
        ))
    }

    /// A ufw rule line that accepts TCP on the first import port, e.g.
    /// `-A ufw-user-input -p tcp --dport 47820:47824 -j ACCEPT` (with or
    /// without `-i <interface>` or `-m multiport --dports …`).
    pub fn allows_import_port(line: &str) -> bool {
        let line = line.trim();
        if !line.starts_with("-A ufw-user-input") || !line.contains("-j ACCEPT") || line.contains("-p udp") {
            return false;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        words.windows(2).any(|w| {
            (w[0] == "--dport" || w[0] == "--dports")
                && w[1].split(',').any(|item| {
                    let mut ends = item.split(':').map(|p| p.parse::<u16>().ok());
                    match (ends.next().flatten(), ends.next()) {
                        (Some(a), None) => a == PORT_FIRST,
                        (Some(a), Some(Some(b))) => (a..=b).contains(&PORT_FIRST),
                        _ => false,
                    }
                })
        })
    }

    fn firewalld() -> Option<ListenCheck> {
        let active = Command::new("systemctl").args(["is-active", "--quiet", "firewalld"]).status().ok()?;
        if !active.success() {
            return None;
        }
        let allowed = Command::new("firewall-cmd")
            .arg(format!("--query-port={PORT_FIRST}/tcp"))
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let range = format!("{PORT_FIRST}-{PORT_LAST}/tcp");
        Some(result(
            "firewalld",
            allowed,
            vec![
                FirewallCommand {
                    label: "Allow on every network".into(),
                    command: format!("sudo firewall-cmd --permanent --add-port={range} && sudo firewall-cmd --reload"),
                },
                FirewallCommand {
                    label: "Undo (remove the rule again)".into(),
                    command: format!("sudo firewall-cmd --permanent --remove-port={range} && sudo firewall-cmd --reload"),
                },
            ],
        ))
    }

    fn result(firewall: &str, allowed: bool, commands: Vec<FirewallCommand>) -> ListenCheck {
        if allowed {
            return ListenCheck {
                can_listen: true,
                firewall: firewall.into(),
                reason: format!("{firewall} allows port {PORT_FIRST}, so this PC can receive."),
                commands: Vec::new(),
                can_open_temp: false,
            };
        }
        ListenCheck {
            can_listen: false,
            firewall: firewall.into(),
            reason: format!(
                "This PC's firewall ({firewall}) blocks incoming connections, so the other device can't \
                 reach it. Exporting still works."
            ),
            commands,
            can_open_temp: has_pkexec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(new_code().len(), 6);
        assert_eq!(parse_code("SBX1:042917").unwrap(), "042917");
        assert_eq!(parse_code(" 123 456 ").unwrap(), "123456");
        assert!(parse_code("12345").is_err());
        assert!(parse_code("12345a").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ufw_rule_lines() {
        use linux::allows_import_port as ok;
        assert!(ok("-A ufw-user-input -p tcp --dport 47820:47824 -j ACCEPT"));
        assert!(ok("-A ufw-user-input -i tailscale0 -p tcp --dport 47820:47824 -j ACCEPT"));
        assert!(ok("-A ufw-user-input -p tcp -m multiport --dports 22,47800:47830 -j ACCEPT"));
        assert!(ok("-A ufw-user-input -p tcp --dport 47820 -j ACCEPT"));
        assert!(!ok("-A ufw-user-input -p udp --dport 47820 -j ACCEPT"));
        assert!(!ok("-A ufw-user-input -p tcp --dport 47821 -j ACCEPT"));
        assert!(!ok("-A ufw-user-input -p tcp --dport 47820 -j DROP"));
    }

    #[test]
    fn tailscale_json() {
        let j = br#"{"Self":{"TailscaleIPs":["100.1.1.1"]},"Peer":{"a":{"TailscaleIPs":["100.105.84.75","fd7a::1"]},"b":{"TailscaleIPs":["fd7a::2"]}}}"#;
        assert_eq!(parse_tailscale_peers(j), vec!["100.105.84.75".parse::<Ipv4Addr>().unwrap()]);
    }
}
