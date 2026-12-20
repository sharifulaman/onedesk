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

/// The private key is encrypted for the current Windows user (DPAPI). Other systems keep it in a
/// file only the owner can read (no keychain integration yet).
#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB}};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let null = std::ptr::null_mut();
    unsafe {
        let ok = if protect { CryptProtectData(&input, std::ptr::null(), null, null as _, null as _, 0, &mut out) }
                 else { CryptUnprotectData(&input, null as _, null, null as _, null as _, 0, &mut out) };
        if ok == 0 { return None; }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Some(v)
    }
}

fn save_key(key: &[u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        let sealed = dpapi(key, true).ok_or("could not encrypt the private key")?;
        return fs::write(dir().join("key.dpapi"), sealed).map_err(|e| e.to_string());
    }
    #[cfg(not(windows))]
    {
        let p = dir().join("key.der");
        fs::write(&p, key).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600)); }
        Ok(())
    }
}

fn load_key() -> Result<Option<Vec<u8>>, String> {
    #[cfg(windows)]
    {
        if let Ok(sealed) = fs::read(dir().join("key.dpapi")) {
            // Never silently regenerate: that would unpair every device.
            return dpapi(&sealed, false).map(Some).ok_or_else(|| "could not decrypt the private key (was it copied from another account?)".into());
        }
        // Upgrade a plain key written by an older version.
        let old = dir().join("key.der");
        let Ok(key) = fs::read(&old) else { return Ok(None) };
        save_key(&key)?;
        let _ = fs::remove_file(old);
        return Ok(Some(key));
    }
    #[cfg(not(windows))]
    Ok(fs::read(dir().join("key.der")).ok())
}

pub fn identity() -> Result<Identity, String> {
    // Several services start at once and must not create two different identities.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let c = dir().join("cert.der");
    if let (Ok(cert), Some(key)) = (fs::read(&c), load_key()?) {
        return Ok(Identity { fp: onedesk_net::quic::fingerprint(&cert), cert, key });
    }
    let id = Identity::generate("onedesk")?;
    save_key(&id.key)?;
    fs::write(c, &id.cert).map_err(|e| e.to_string())?;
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
/// Network card addresses of paired devices, learned from their adverts (used by Wake-on-LAN).
pub fn macs(fp: &Fingerprint) -> Vec<[u8; 6]> {
    let key = hex(fp);
    let text = fs::read_to_string(dir().join("macs.txt")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once(' ')).find(|l| l.0 == key).map_or_else(Vec::new, |l| crate::wake::parse_macs(l.1))
}
pub fn set_macs(fp: &Fingerprint, list: &str) {
    let clean: Vec<String> = crate::wake::parse_macs(list).iter().map(crate::wake::format_mac).collect();
    if clean.is_empty() || macs(fp).iter().map(crate::wake::format_mac).eq(clean.iter().cloned()) { return; }
    let key = hex(fp);
    let p = dir().join("macs.txt");
    let mut out: String = fs::read_to_string(&p).unwrap_or_default().lines().filter(|l| !l.starts_with(&key)).map(|l| format!("{l}\n")).collect();
    out.push_str(&format!("{key} {}\n", clean.join(",")));
    let _ = fs::write(p, out);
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
mod tests { use super::*;
    #[cfg(windows)] #[test] fn dpapi_roundtrip() { let sealed = dpapi(b"secret key", true).unwrap(); assert_ne!(sealed, b"secret key"); assert_eq!(dpapi(&sealed, false).unwrap(), b"secret key"); }
    #[test] fn hex_roundtrip() { let f = [7u8; 32]; assert_eq!(unhex(&hex(&f)), Some(f)); assert_eq!(unhex("zz"), None); } }
