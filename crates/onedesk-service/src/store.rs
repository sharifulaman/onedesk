//! Per-user state in %APPDATA%\onedesk (or ~/.onedesk): this device's identity and the paired-peer list.
//! NOTE: the private key is a plain file for now; the spec calls for the OS keychain (not done).
use onedesk_net::{pairing::Fingerprint, quic::Identity};
use std::{fs, path::PathBuf};

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ONEDESK_DIR") { let d = PathBuf::from(d); let _ = fs::create_dir_all(&d); return d; }
    let base = std::env::var_os("APPDATA").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| ".".into());
    let d = base.join("onedesk"); let _ = fs::create_dir_all(&d); d
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Option<Fingerprint> {
    if s.len() != 64 { return None; }
    let mut o = [0u8; 32];
    for i in 0..32 { o[i] = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?; }
    Some(o)
}

pub fn identity() -> Result<Identity, String> {
    let (c, k) = (dir().join("cert.der"), dir().join("key.der"));
    if let (Ok(cert), Ok(key)) = (fs::read(&c), fs::read(&k)) {
        return Ok(Identity { fp: onedesk_net::quic::fingerprint(&cert), cert, key });
    }
    let id = Identity::generate("onedesk")?;
    fs::write(c, &id.cert).and_then(|_| fs::write(k, &id.key)).map_err(|e| e.to_string())?;
    Ok(id)
}

/// peers.txt lines: `<64-hex fingerprint> <label>`
pub fn peers_labelled() -> Vec<(Fingerprint, String)> {
    fs::read_to_string(dir().join("peers.txt")).unwrap_or_default().lines().filter_map(|l| {
        let (h, label) = l.trim().split_once(' ').unwrap_or((l.trim(), ""));
        unhex(h).map(|f| (f, if label.is_empty() { format!("Device {}", &h[..8]) } else { label.to_string() }))
    }).collect()
}
pub fn peers() -> Vec<Fingerprint> { peers_labelled().into_iter().map(|p| p.0).collect() }
fn write_peers(p: &[(Fingerprint, String)]) -> Result<(), String> {
    let t: String = p.iter().map(|(f, l)| format!("{} {}\n", hex(f), l.replace('\n', " "))).collect();
    fs::write(dir().join("peers.txt"), t).map_err(|e| e.to_string())
}
pub fn add_peer(fp: Fingerprint, label: &str) -> Result<(), String> {
    let mut p = peers_labelled();
    if p.iter().any(|x| x.0 == fp) { return Ok(()); }
    p.push((fp, label.to_string())); write_peers(&p)
}
pub fn remove_peer(fp: &Fingerprint) -> Result<bool, String> {
    let mut p = peers_labelled(); let n = p.len(); p.retain(|x| &x.0 != fp); write_peers(&p)?; Ok(p.len() != n)
}
/// Display name of this device (shown to peers). Defaults to the computer name.
pub fn device_name() -> String {
    if let Ok(n) = fs::read_to_string(dir().join("name.txt")) { let n = n.trim(); if !n.is_empty() { return n.to_string(); } }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| if cfg!(target_os = "android") { "Android device".into() } else if cfg!(target_os = "ios") { "iPhone".into() } else { "My device".into() })
}
pub fn set_device_name(name: &str) -> Result<String, String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if n.is_empty() { return Err("name cannot be empty".into()); }
    fs::write(dir().join("name.txt"), &n).map_err(|e| e.to_string())?; Ok(n)
}
/// Short, non-secret id (first 8 hex of the certificate fingerprint) used to recognise a device in discovery.
pub fn short_id() -> String { identity().map(|i| hex(&i.fp)[..8].to_string()).unwrap_or_default() }

pub fn parse_fp(s: &str) -> Option<Fingerprint> { unhex(s) }

#[cfg(test)]
mod tests { use super::*; #[test] fn hex_roundtrip() { let f = [7u8; 32]; assert_eq!(unhex(&hex(&f)), Some(f)); assert_eq!(unhex("zz"), None); } }
