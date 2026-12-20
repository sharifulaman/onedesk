//! Wake-on-LAN: each device advertises its network card addresses, paired devices remember them and
//! can send the "magic packet" later. The sleeping PC's firmware/adapter must have the feature enabled.
use crate::store;
use onedesk_net::pairing::Fingerprint;

const MAX: usize = 6;

pub fn format_mac(m: &[u8; 6]) -> String { m.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":") }

/// Comma-separated `aa:bb:cc:dd:ee:ff`; anything malformed or all-zero is dropped.
pub fn parse_macs(s: &str) -> Vec<[u8; 6]> {
    s.split(',').filter_map(|m| {
        let v: Vec<u8> = m.trim().split(':').map(|h| u8::from_str_radix(h, 16)).collect::<Result<_, _>>().ok()?;
        let m: [u8; 6] = v.try_into().ok()?;
        (m != [0; 6]).then_some(m)
    }).take(MAX).collect()
}

/// This device's adapters, as advertised. Empty on phones.
pub fn local_macs() -> String {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let Ok(it) = mac_address::MacAddressIterator::new() else { return String::new() };
        it.map(|m| m.bytes()).filter(|m| *m != [0; 6]).take(MAX).map(|m| format_mac(&m)).collect::<Vec<_>>().join(",")
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    String::new()
}

/// Six 0xFF bytes followed by the address sixteen times.
fn magic(mac: [u8; 6]) -> Vec<u8> {
    let mut p = vec![0xFF; 6];
    for _ in 0..16 { p.extend_from_slice(&mac); }
    p
}

pub fn wake(fp: &Fingerprint) -> Result<(), String> {
    let macs = store::macs(fp);
    if macs.is_empty() { return Err("That device has not been seen on the network yet, so its address is unknown.".into()); }
    let s = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    s.set_broadcast(true).map_err(|e| e.to_string())?;
    for m in macs { s.send_to(&magic(m), "255.255.255.255:9").map_err(|e| e.to_string())?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packet_and_parsing() {
        let m = [0xaa, 1, 2, 3, 4, 0xff];
        assert_eq!(parse_macs(&format!("{},00:00:00:00:00:00,junk", format_mac(&m))), vec![m]);
        let p = magic(m);
        assert_eq!(p.len(), 102); assert_eq!(&p[..6], &[0xFF; 6]); assert_eq!(&p[96..], &m);
    }
}
