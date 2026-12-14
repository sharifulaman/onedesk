//! Screen streaming: a PC sends JPEG frames of its screen to a paired device (PC, tablet or phone).
//! Wire format on one QUIC uni stream: repeated [u32 big-endian length][JPEG bytes].
use crate::{discovery, store, task::{run_thread, Handle, On}};
use onedesk_net::quic::{self, Trust};
use std::time::Duration;

/// Receives each frame (JPEG bytes).
pub type OnFrame = std::sync::Arc<dyn Fn(Vec<u8>) + Send + Sync>;
const MAX_FRAME: usize = 8 * 1024 * 1024;

/// View a paired PC's screen. `addr` empty/"auto" finds a streaming PC on the network.
pub fn start_view(addr: &str, on: On, on_frame: OnFrame) -> Result<Handle, String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let auto = addr.trim().is_empty() || addr == "auto";
    let fixed: Option<std::net::SocketAddr> = if auto { None } else { Some(addr.trim().parse().map_err(|e| format!("bad address: {e}"))?) };
        let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let ep = quic::endpoint(&id, Trust::pinned(peers), "0.0.0.0:0".parse().unwrap())?;
        let mut backoff = 1u64;
        'outer: loop {
            if *stop.borrow() { break; }
            on2("searching", "");
            let cands = match fixed { Some(a) => vec![a], None => tokio::select! {
                f = discovery::find_async("screen", None, Duration::from_secs(3)) => f, _ = stop.changed() => break 'outer } };
            let mut conn = None;
            for a in cands { if let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(4), quic::dial(&ep, a)).await { conn = Some(c); break } }
            if let Some(conn) = conn {
                backoff = 1;
                // The host opens the stream when it starts sending; wait for it.
                let r = tokio::select! { r = conn.accept_uni() => r.ok(), _ = stop.changed() => None };
                if let Some(mut rx) = r {
                    on2("connected", "");
                    loop {
                        let mut len = [0u8; 4];
                        let got = tokio::select! { r = rx.read_exact(&mut len) => r.is_ok(), _ = stop.changed() => false };
                        if !got { break; }
                        let n = u32::from_be_bytes(len) as usize;
                        if n == 0 || n > MAX_FRAME { break; }
                        let mut buf = vec![0u8; n];
                        if rx.read_exact(&mut buf).await.is_err() { break; }
                        on_frame(buf);
                    }
                }
                conn.close(0u32.into(), b"");
                if *stop.borrow() { break; }
                on2("disconnected", "");
            }
            tokio::select! { _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}, _ = stop.changed() => break }
            backoff = (backoff * 2).min(10);
        }
        ep.close(0u32.into(), b"");
        Ok(())
    }))
}

/// Capture one frame of the primary monitor as JPEG, downscaled so it is at most `max_w` wide.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn grab_jpeg(mon: &xcap::Monitor, max_w: u32, quality: u8) -> Result<Vec<u8>, String> {
    let img = mon.capture_image().map_err(|e| e.to_string())?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let raw = img.into_raw(); // RGBA
    let f = ((w as u32 + max_w - 1) / max_w).max(1) as usize; // integer box-downscale factor
    let (ow, oh) = (w / f, h / f);
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh { for x in 0..ow {
        let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
        for dy in 0..f { for dx in 0..f { let i = ((y * f + dy) * w + (x * f + dx)) * 4; r += raw[i] as u32; g += raw[i + 1] as u32; b += raw[i + 2] as u32; } }
        let n = (f * f) as u32; rgb.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
    } }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality).encode(&rgb, ow as u16, oh as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Stream this PC's primary screen to any paired device that connects.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_host(bind: &str, fps: u32, on: On) -> Result<Handle, String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let bind: std::net::SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let ep = quic::endpoint(&id, Trust::pinned(peers), bind)?;
        let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
        let mon = xcap::Monitor::all().map_err(|e| e.to_string())?.into_iter().find(|m| m.is_primary().unwrap_or(false))
            .or_else(|| xcap::Monitor::all().ok().and_then(|v| v.into_iter().next())).ok_or("no screen found")?;
        grab_jpeg(&mon, 1920, 60)?; // fail early (e.g. screen-capture permission denied on macOS)
        let _ad = discovery::advertise("screen", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        on2("listening", "");
        let frame_time = Duration::from_millis(1000 / fps.clamp(1, 30) as u64);
        loop {
            let inc = tokio::select! { i = ep.accept() => match i { Some(i) => i, None => break }, _ = stop.changed() => break };
            let Ok(conn) = inc.await else { continue };
            let Ok(mut tx) = conn.open_uni().await else { continue };
            on2("connected", &conn.remote_address().ip().to_string());
            loop {
                let t = std::time::Instant::now();
                if *stop.borrow() { break; }
                let jpg = match grab_jpeg(&mon, 1920, 60) { Ok(j) => j, Err(e) => { on2("error", &e); break } };
                let mut msg = (jpg.len() as u32).to_be_bytes().to_vec(); msg.extend_from_slice(&jpg);
                let sent = tokio::select! { r = tx.write_all(&msg) => r.is_ok(), _ = conn.closed() => false, _ = stop.changed() => false };
                if !sent { break; }
                if let Some(rest) = frame_time.checked_sub(t.elapsed()) { tokio::time::sleep(rest).await; }
            }
            conn.close(0u32.into(), b"");
            if *stop.borrow() { break; }
            on2("listening", "");
        }
        ep.close(0u32.into(), b"");
        Ok(())
    }))
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    // Needs a real display: `cargo test -p onedesk-service -- --ignored`
    #[test] #[ignore]
    fn screen_frames_arrive_as_jpeg() {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("onedesk-test-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &d);
        store::add_peer(store::identity().unwrap().fp, "self").unwrap(); // one identity plays both roles
        let quiet: On = Arc::new(|_, _| {});
        let _host = start_host("127.0.0.1:24861", 10, quiet.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let got: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
        let g2 = got.clone();
        let _view = start_view("127.0.0.1:24861", quiet, Arc::new(move |f| g2.lock().unwrap().push(f))).unwrap();
        for _ in 0..100 { if got.lock().unwrap().len() >= 3 { break; } std::thread::sleep(Duration::from_millis(100)); }
        let frames = got.lock().unwrap();
        assert!(frames.len() >= 3, "got {} frames", frames.len());
        assert_eq!(&frames[0][..2], &[0xFF, 0xD8]);
        println!("frame bytes: {}", frames[0].len());
        let _ = std::fs::remove_dir_all(d);
    }
}
