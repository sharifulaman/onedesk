//! Shared by the CLI and the Tauri app: on-disk identity/peers and the pairing flows.
pub mod store;
pub mod remote;
pub mod discovery;
pub mod task;
pub mod screen;
pub mod transfer;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod video;
pub mod wake;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod sharing;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod clipboard;
use onedesk_net::{pairing::{self, Fingerprint}, quic::{self, Identity, Trust}};
use tokio::task::JoinHandle;

fn addr(a: &str) -> Result<std::net::SocketAddr, String> { a.parse().map_err(|e| format!("bad address '{a}': {e}")) }

/// Fresh single-use 6-digit code.
pub fn new_code() -> String {
    let n = uuid::Uuid::new_v4().as_u128() % 1_000_000;
    format!("{n:06}")
}

async fn finish(conn: &quinn::Connection, tx: &mut quinn::SendStream, rx: &mut quinn::RecvStream, code: &str, id: &Identity) -> Result<(Fingerprint, String), String> {
    let mut s = tokio::io::join(rx, tx);
    let (fp, name) = pairing::pair(&mut s, code, id.fp, &store::device_name()).await.map_err(|e| match e { pairing::PairError::BadCode => "wrong code".to_string(), e => format!("pairing failed: {e:?}") })?;
    if quic::peer_fingerprint(conn) != Some(fp) { return Err("TLS certificate does not match (possible man-in-the-middle)".into()); }
    store::add_peer(fp, if name.trim().is_empty() { "Unnamed device" } else { name.trim() })?;
    Ok((fp, name))
}

/// Listen for ONE pairing attempt with a fresh code. A failed attempt consumes the code (no online brute force).
/// Returns the code to display and a handle resolving to the new peer's fingerprint. `timeout_s` bounds the wait.
pub fn pair_host(bind: &str, timeout_s: u64) -> Result<(String, JoinHandle<Result<(Fingerprint, String), String>>), String> {
    let id = store::identity()?;
    let ep = quic::endpoint(&id, Trust::pairing_mode(), addr(bind)?)?;
    let code = new_code();
    let c = code.clone();
    let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
    // Withdrawn automatically when this task ends. Failure is non-fatal: typing the address still works.
    let ad = discovery::advertise("pair", port, Some(&code)).ok();
    let h = tokio::spawn(async move {
        let _ad = ad;
        let run = async {
            let conn = ep.accept().await.ok_or("closed")?.await.map_err(|e| e.to_string())?;
            let (mut tx, mut rx) = conn.accept_bi().await.map_err(|e| e.to_string())?;
            let r = finish(&conn, &mut tx, &mut rx, &c, &id).await;
            let _ = tx.finish(); r
        };
        let r = tokio::time::timeout(std::time::Duration::from_secs(timeout_s), run).await.unwrap_or_else(|_| Err("timed out".into()));
        ep.close(0u32.into(), b""); r
    });
    Ok((code, h))
}

/// Find the device showing `code` on the LAN (no address needed) and pair with it.
pub async fn pair_auto(code: &str) -> Result<(Fingerprint, String), String> {
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 6 { return Err("code must be 6 digits".into()); }
    let found = discovery::find_async("pair", Some(digits.clone()), std::time::Duration::from_secs(5)).await;
    if found.is_empty() { return Err("No device found nearby showing that code. Check the code and that both devices are on the same Wi-Fi, or enter its address.".into()); }
    let mut last = String::new();
    for a in found {
        match tokio::time::timeout(std::time::Duration::from_secs(5), pair_with(&a.to_string(), &digits)).await {
            Ok(Ok(fp)) => return Ok(fp), Ok(Err(e)) => last = e, Err(_) => last = "timed out".into(),
        }
    }
    Err(last)
}

pub async fn pair_with(target: &str, code: &str) -> Result<(Fingerprint, String), String> {
    let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if code.len() != 6 { return Err("code must be 6 digits".into()); }
    let id = store::identity()?;
    let ep = quic::endpoint(&id, Trust::pairing_mode(), "0.0.0.0:0".parse().unwrap())?;
    let conn = quic::dial(&ep, addr(target)?).await?;
    let (mut tx, mut rx) = conn.open_bi().await.map_err(|e| e.to_string())?;
    let r = finish(&conn, &mut tx, &mut rx, &code, &id).await;
    // Let our payload reach the host before closing, so it can report the same outcome (e.g. wrong code).
    let _ = tx.finish();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), tx.stopped()).await;
    conn.close(0u32.into(), b""); ep.close(0u32.into(), b""); r
}

/// Tests set the process-global ONEDESK_DIR, so they must not overlap.
#[cfg(test)]
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    // Both "devices" live in one process, so they share ONEDESK_DIR: identity is shared (same fingerprint)
    // which is fine for exercising the flow; cross-device distinctness is covered in onedesk-net tests.
    #[tokio::test]
    async fn pair_flow_and_single_attempt() {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("onedesk-test-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &d);
        let (code, h) = pair_host("127.0.0.1:24831", 10).unwrap();
        assert_eq!(code.len(), 6);
        let wrong = if code == "000000" { "000001" } else { "000000" };
        assert_eq!(pair_with("127.0.0.1:24831", "12ab").await.err().as_deref(), Some("code must be 6 digits"));
        assert_eq!(pair_with("127.0.0.1:24831", wrong).await.err().as_deref(), Some("wrong code"));
        assert_eq!(h.await.unwrap().err().as_deref(), Some("wrong code"));
        assert!(store::peers().is_empty());
        // code was consumed: second host with right code works
        let (code, h) = pair_host("127.0.0.1:24832", 10).unwrap();
        let (fp, host_name) = pair_with("127.0.0.1:24832", &code).await.unwrap();
        assert_eq!(h.await.unwrap().unwrap().0, fp);
        assert_eq!(host_name, store::device_name());
        assert_eq!(store::peers_labelled()[0].1, host_name);
        assert!(store::remove_peer(&fp).unwrap()); assert!(store::peers().is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}
