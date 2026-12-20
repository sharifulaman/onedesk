//! Zero-config LAN discovery (mDNS). One service type, `_onedesk._udp.local.`, with TXT `k` = pair | host | recv.
//!
//! Pairing adverts also carry a 4-bit hint of the one-time code (`h`, salted by a per-advert nonce `n`) so
//! `pair <code>` can pick its device out of several without typing an address. 4 bits only: a full hash would
//! let anyone on the LAN brute-force the 6-digit code offline. The hint makes a blind guess ~16x likelier to
//! succeed (still ~1 in 62,500, one attempt per code), and the SPAKE2 exchange remains the real authentication.
use crate::store;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use sha2::{Digest, Sha256};
use std::{net::{IpAddr, SocketAddr}, time::{Duration, Instant}};

const TY: &str = "_onedesk._udp.local.";

/// IPv6 link-local (fe80::/10) cannot be dialled without an interface scope, so never offer it.
fn usable(ip: &IpAddr) -> bool {
    match ip { IpAddr::V4(v) => !v.is_unspecified() && !v.is_loopback(), IpAddr::V6(v) => !v.is_unspecified() && !v.is_loopback() && (v.segments()[0] & 0xffc0) != 0xfe80 }
}

/// Keeps the advert alive; dropping it withdraws it.
pub struct Advert { daemon: ServiceDaemon, full: String }
impl Drop for Advert {
    fn drop(&mut self) { let _ = self.daemon.unregister(&self.full); let _ = self.daemon.shutdown(); }
}

pub fn hint(nonce: &str, code: &str) -> String {
    let h = Sha256::digest(format!("onedesk-hint|{nonce}|{code}"));
    format!("{:x}", h[0] & 0x0f)
}

pub fn advertise(kind: &str, port: u16, code: Option<&str>) -> Result<Advert, String> {
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let nonce: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let inst = format!("onedesk-{kind}-{nonce}");
    let mut props = vec![("k".to_string(), kind.to_string()), ("name".to_string(), store::device_name()), ("id".to_string(), store::short_id()),
        ("os".to_string(), std::env::consts::OS.to_string())];
    let macs = crate::wake::local_macs();
    if !macs.is_empty() { props.push(("mac".into(), macs)); }
    if let Some(c) = code { props.push(("n".into(), nonce.clone())); props.push(("h".into(), hint(&nonce, c))); }
    let info = ServiceInfo::new(TY, &inst, &format!("{inst}.local."), "", port, &props[..]).map_err(|e| e.to_string())?.enable_addr_auto();
    let full = info.get_fullname().to_string();
    daemon.register(info).map_err(|e| e.to_string())?;
    Ok(Advert { daemon, full })
}

/// Blocking. Returns candidate addresses (IPv4 first) of devices advertising `kind` (and matching `code`'s hint).
pub fn find(kind: &str, code: Option<&str>, wait: Duration) -> Vec<SocketAddr> {
    let Ok(daemon) = ServiceDaemon::new() else { return vec![] };
    let Ok(rx) = daemon.browse(TY) else { return vec![] };
    let mut deadline = Instant::now() + wait;
    let mut out: Vec<SocketAddr> = vec![];
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(ev) = rx.recv_timeout(left) else { break };
        let ServiceEvent::ServiceResolved(info) = ev else { continue };
        if info.get_property_val_str("k") != Some(kind) { continue; }
        if let Some(c) = code {
            match (info.get_property_val_str("n"), info.get_property_val_str("h")) {
                (Some(n), Some(h)) if hint(n, c) == h => {}
                _ => continue,
            }
        }
        for ip in info.get_addresses().iter().filter(|a| usable(a)) {
            let ip: IpAddr = *ip;
            let sa = SocketAddr::new(ip, info.get_port());
            if !out.contains(&sa) { if ip.is_ipv4() { out.insert(0, sa) } else { out.push(sa) } }
        }
        if !out.is_empty() { deadline = deadline.min(Instant::now() + Duration::from_millis(400)); } // short grace for more
    }
    let _ = daemon.shutdown();
    out
}

/// A OneDesk device seen on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nearby { pub name: String, pub kind: String, pub id: String, pub os: String, pub addr: SocketAddr }

fn rank(kind: &str) -> u8 { match kind { "pair" => 3, "recv" | "host" => 2, _ => 1 } }

/// Blocking. Every OneDesk device currently advertising (excluding this one), one entry per device.
pub fn scan(wait: Duration) -> Vec<Nearby> {
    let me = store::short_id();
    let Ok(daemon) = ServiceDaemon::new() else { return vec![] };
    let Ok(rx) = daemon.browse(TY) else { return vec![] };
    let deadline = Instant::now() + wait;
    let mut out: Vec<Nearby> = vec![];
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(ev) = rx.recv_timeout(left) else { break };
        let ServiceEvent::ServiceResolved(info) = ev else { continue };
        let g = |k: &str| info.get_property_val_str(k).unwrap_or("").to_string();
        let (kind, id) = (g("k"), g("id"));
        if kind.is_empty() || (!id.is_empty() && id == me) { continue; }
        let mac = g("mac");
        if !mac.is_empty() && id.len() == 8 {
            if let Some(fp) = store::peers().into_iter().find(|f| store::hex(f).starts_with(&id)) { store::set_macs(&fp, &mac); }
        }
        let mut addrs: Vec<IpAddr> = info.get_addresses().iter().copied().filter(usable).collect();
        addrs.sort_by_key(|a| !a.is_ipv4());
        let Some(ip) = addrs.first() else { continue };
        let n = Nearby { name: if g("name").is_empty() { "Unnamed device".into() } else { g("name") }, kind: kind.clone(), id: id.clone(), os: g("os"), addr: SocketAddr::new(*ip, info.get_port()) };
        match out.iter_mut().find(|o| !id.is_empty() && o.id == id) { // one entry per device: keep the most actionable advert
            Some(o) => if rank(&n.kind) > rank(&o.kind) || (rank(&n.kind) == rank(&o.kind) && n.addr.is_ipv4() && !o.addr.is_ipv4()) { *o = n },
            None => out.push(n),
        }
    }
    let _ = daemon.shutdown();
    out
}

pub async fn scan_async(wait: Duration) -> Vec<Nearby> { tokio::task::spawn_blocking(move || scan(wait)).await.unwrap_or_default() }

pub async fn find_async(kind: &'static str, code: Option<String>, wait: Duration) -> Vec<SocketAddr> {
    tokio::task::spawn_blocking(move || find(kind, code.as_deref(), wait)).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn link_local_v6_is_not_offered() {
        assert!(!usable(&"fe80::1".parse().unwrap())); assert!(usable(&"192.168.1.5".parse().unwrap())); assert!(usable(&"2001:db8::1".parse().unwrap()));
        assert!(!usable(&"127.0.0.1".parse().unwrap()));
    }
    #[test] fn hint_is_one_nibble_and_salted() {
        let h = hint("aaaa", "123456"); assert_eq!(h.len(), 1);
        assert_eq!(h, hint("aaaa", "123456"));
        // different nonce => (usually) different hint; at least check it is stable per nonce
        assert!((0..32).any(|i| hint(&format!("n{i}"), "123456") != h));
    }
    // Multicast is unreliable on CI runners: run locally with `cargo test -p onedesk-service -- --ignored`.
    #[test] #[ignore] fn advertise_then_find_with_matching_code() {
        let _a = advertise("pair", 24899, Some("527309")).unwrap();
        let hit = find("pair", Some("527309"), Duration::from_secs(6));
        assert!(hit.iter().any(|a| a.port() == 24899), "not found: {hit:?}");
        // the hint of a different code must (almost always) not match; try a few so 1/16 collisions cannot flake
        let misses = ["000001", "000002", "000003", "000004", "000005", "000006"].iter().filter(|c| hint("x", c) != hint("x", "527309")).count();
        assert!(misses > 0);
    }
}
