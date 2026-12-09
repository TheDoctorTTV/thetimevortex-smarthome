//! Finding Tuya devices on the LAN.
//!
//! Two methods run together: listening for the UDP discovery broadcasts most
//! devices send every few seconds, and a TCP sweep of the local subnet for the
//! Tuya control port (works even when a firewall drops the broadcasts).

use crate::tuya;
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

/// The IPv4 hosts on this machine's LAN(s), excluding itself.
fn lan_hosts() -> Vec<Ipv4Addr> {
    let mut hosts = Vec::new();
    let Ok(ifaces) = if_addrs::get_if_addrs() else { return hosts };
    for iface in ifaces {
        if iface.is_loopback() {
            continue;
        }
        let name = iface.name.to_lowercase();
        if ["docker", "br-", "veth", "virbr", "tailscale", "tun", "wg", "zt", "vmnet", "vboxnet"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            continue;
        }
        let if_addrs::IfAddr::V4(v4) = iface.addr else { continue };
        if !v4.ip.is_private() {
            continue;
        }
        // Sweep at most a /22 (1022 hosts); fall back to the /24 around us.
        let mut prefix = u32::from(v4.netmask).count_ones();
        if prefix < 22 {
            prefix = 24;
        }
        let mask = if prefix >= 32 { u32::MAX } else { !(u32::MAX >> prefix) };
        let me = u32::from(v4.ip);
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

/// IPs on the LAN that accept connections on the Tuya control port.
pub async fn sweep_tuya_port() -> Vec<String> {
    let hosts = lan_hosts();
    crate::info!("Sweeping {} addresses for port {}", hosts.len(), tuya::PORT);
    let sem = Arc::new(Semaphore::new(128));
    let mut tasks = Vec::with_capacity(hosts.len());
    for ip in hosts {
        let sem = sem.clone();
        tasks.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.ok()?;
            let addr = SocketAddr::from((ip, tuya::PORT));
            match timeout(Duration::from_millis(700), TcpStream::connect(addr)).await {
                Ok(Ok(_)) => Some(ip.to_string()),
                _ => None,
            }
        }));
    }
    let mut open = Vec::new();
    for t in tasks {
        if let Ok(Some(ip)) = t.await {
            open.push(ip);
        }
    }
    open
}
