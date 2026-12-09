//! Finding devices on the LAN.
//!
//! Tuya: listen for the UDP discovery broadcasts most devices send every few
//! seconds. Kasa: send a `get_sysinfo` broadcast and collect the replies.
//! Both are backed by a TCP sweep of the local subnet for each protocol's
//! control port, which works even when a firewall drops the broadcasts.
//! (Linux firewalls such as ufw drop Kasa's replies: they come back from the
//! bulb's own IP, which doesn't match the broadcast address we sent to.)

use crate::{kasa, tuya};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{Mutex, Semaphore};
use tokio::time::{timeout, Instant};

#[derive(Clone, Debug)]
pub struct Broadcast {
    pub ip: String,
    pub version: String,
}

/// Listen for discovery broadcasts. Returns device id -> what it announced.
pub async fn listen_broadcasts(dur: Duration) -> HashMap<String, Broadcast> {
    let found = Arc::new(Mutex::new(HashMap::new()));
    let deadline = Instant::now() + dur;
    let mut tasks = Vec::new();

    for port in [6666u16, 6667, 7000] {
        let sock = match bind_reuse(port) {
            Ok(s) => s,
            Err(e) => {
                crate::warn!("Can't listen on UDP {port} for discovery: {e}");
                continue;
            }
        };
        let found = found.clone();
        tasks.push(tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            while let Ok(Ok((n, from))) = tokio::time::timeout_at(deadline, sock.recv_from(&mut buf)).await {
                let Some(v) = tuya::decode_broadcast(&buf[..n]) else { continue };
                let Some(id) = v.get("gwId").and_then(|x| x.as_str()) else { continue };
                let ip = v
                    .get("ip")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| from.ip().to_string());
                let version = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
                found.lock().await.insert(id.to_string(), Broadcast { ip, version });
            }
        }));
    }
    for t in tasks {
        let _ = t.await;
    }
    let map = found.lock().await.clone();
    map
}

fn bind_reuse(port: u16) -> std::io::Result<UdpSocket> {
    let std_sock = std::net::UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))?;
    std_sock.set_broadcast(true)?;
    std_sock.set_nonblocking(true)?;
    UdpSocket::from_std(std_sock)
}

/// This machine's private IPv4 networks: (own address, netmask). Virtual
/// interfaces (Docker, VPNs such as Tailscale) are skipped.
fn lan_nets() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else { return Vec::new() };
    ifaces
        .into_iter()
        .filter(|iface| !iface.is_loopback())
        .filter(|iface| {
            let name = iface.name.to_lowercase();
            !["docker", "br-", "veth", "virbr", "tailscale", "tun", "wg", "zt", "vmnet", "vboxnet"]
                .iter()
                .any(|p| name.starts_with(p))
        })
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V4(v4) if v4.ip.is_private() => Some((v4.ip, v4.netmask)),
            _ => None,
        })
        .collect()
}

/// The IPv4 hosts on this machine's LAN(s), excluding itself.
pub fn lan_hosts() -> Vec<Ipv4Addr> {
    let mut hosts = Vec::new();
    for (ip, netmask) in lan_nets() {
        // Sweep at most a /22 (1022 hosts); fall back to the /24 around us.
        let mut prefix = u32::from(netmask).count_ones();
        if prefix < 22 {
            prefix = 24;
        }
        let mask = if prefix >= 32 { u32::MAX } else { !(u32::MAX >> prefix) };
        let me = u32::from(ip);
        let net = me & mask;
        let bcast = net | !mask;
        for a in (net + 1)..bcast {
            if a != me {
                hosts.push(Ipv4Addr::from(a));
            }
        }
    }
    hosts.sort();
    hosts.dedup();
    hosts
}

/// Where to send a broadcast: the general one plus each LAN's own broadcast
/// address (more reliable when the machine has several network interfaces).
fn broadcast_targets() -> Vec<Ipv4Addr> {
    let mut out = vec![Ipv4Addr::BROADCAST];
    for (ip, netmask) in lan_nets() {
        out.push(Ipv4Addr::from(u32::from(ip) | !u32::from(netmask)));
    }
    out.sort();
    out.dedup();
    out
}

/// Which LAN hosts accept TCP connections on each of these ports. One pass
/// over the hosts, all ports at once. Returns port -> IPs.
pub async fn sweep_ports(ports: &[u16]) -> HashMap<u16, Vec<String>> {
    let hosts = lan_hosts();
    crate::info!("Sweeping {} addresses for port(s) {ports:?}", hosts.len());
    // Two ports doubled the work, so twice the parallel connections keeps a
    // /22 sweep at about 6 s (most addresses time out after 700 ms).
    let sem = Arc::new(Semaphore::new(256));
    let mut tasks = Vec::with_capacity(hosts.len() * ports.len());
    for ip in hosts {
        for &port in ports {
            let sem = sem.clone();
            tasks.push(tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.ok()?;
                let addr = SocketAddr::from((ip, port));
                match timeout(Duration::from_millis(700), TcpStream::connect(addr)).await {
                    Ok(Ok(_)) => Some((port, ip.to_string())),
                    _ => None,
                }
            }));
        }
    }
    let mut open: HashMap<u16, Vec<String>> = ports.iter().map(|&p| (p, Vec::new())).collect();
    for t in tasks {
        if let Ok(Some((port, ip))) = t.await {
            open.entry(port).or_default().push(ip);
        }
    }
    open
}

/// A Kasa device that answered: its IP and what it said about itself.
#[derive(Clone, Debug)]
pub struct KasaFound {
    pub ip: String,
    pub info: kasa::Info,
}

/// Broadcast Kasa's `get_sysinfo` on UDP 9999 and collect replies for `dur`.
/// Over UDP the message has no length prefix. Returns device id -> found.
pub async fn kasa_broadcast(dur: Duration) -> HashMap<String, KasaFound> {
    let mut found = HashMap::new();
    let sock = match bind_reuse(0) {
        Ok(s) => s,
        Err(e) => {
            crate::warn!("Can't open a UDP socket for Kasa discovery: {e}");
            return found;
        }
    };
    let msg = kasa::encrypt(br#"{"system":{"get_sysinfo":{}}}"#);
    for target in broadcast_targets() {
        let _ = sock.send_to(&msg, SocketAddr::from((target, kasa::PORT))).await;
    }
    let deadline = Instant::now() + dur;
    let mut buf = [0u8; 4096];
    while let Ok(Ok((n, from))) = tokio::time::timeout_at(deadline, sock.recv_from(&mut buf)).await {
        let Ok(reply) = serde_json::from_slice(&kasa::decrypt(&buf[..n])) else { continue };
        match kasa::parse_info(&reply) {
            Ok(info) => {
                found.insert(info.id.clone(), KasaFound { ip: from.ip().to_string(), info });
            }
            Err(e) => crate::warn!("Kasa device at {} answered, but: {e}", from.ip()),
        }
    }
    found
}

/// Ask each IP over TCP who it is (for Kasa devices whose broadcast reply
/// didn't arrive). Returns device id -> found.
pub async fn kasa_identify(ips: Vec<String>) -> HashMap<String, KasaFound> {
    let sem = Arc::new(Semaphore::new(16));
    let tasks: Vec<_> = ips
        .into_iter()
        .map(|ip| {
            let sem = sem.clone();
            tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.ok()?;
                match kasa::get_info(&ip, Duration::from_secs(3)).await {
                    Ok(info) => Some(KasaFound { ip, info }),
                    Err(e) => {
                        crate::warn!("Port {} is open on {ip}, but: {e}", kasa::PORT);
                        None
                    }
                }
            })
        })
        .collect();
    let mut found = HashMap::new();
    for t in tasks {
        if let Ok(Some(k)) = t.await {
            found.insert(k.info.id.clone(), k);
        }
    }
    found
}
