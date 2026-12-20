//! Screen streaming: a PC sends JPEG frames of its screen to a paired device (PC, tablet or phone).
//! Wire format on one QUIC uni stream: repeated [u32 big-endian length][JPEG bytes].
use crate::{discovery, store, task::{run_thread, Handle, On}};
use onedesk_net::quic::{self, Trust};
use onedesk_proto::Msg;
use tokio::sync::mpsc;
use std::time::Duration;

/// Receives each frame (JPEG bytes).
pub type OnFrame = std::sync::Arc<dyn Fn(Vec<u8>) + Send + Sync>;
const MAX_FRAME: usize = 8 * 1024 * 1024;

/// Only input may come back from a viewer.
pub fn is_input(m: &Msg) -> bool {
    matches!(m, Msg::Enter { .. } | Msg::Leave | Msg::MouseAbs { .. } | Msg::MouseButton { .. } | Msg::Scroll { .. } | Msg::Key { .. })
}

/// View a paired PC's screen. `addr` empty/"auto" finds a streaming PC on the network.
/// The returned sender controls the other PC, if it allows that.
pub fn start_view(addr: &str, on: On, on_frame: OnFrame) -> Result<(Handle, mpsc::UnboundedSender<Msg>), String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let auto = addr.trim().is_empty() || addr == "auto";
    let fixed: Option<std::net::SocketAddr> = if auto { None } else { Some(addr.trim().parse().map_err(|e| format!("bad address: {e}"))?) };
        let on2 = on.clone();
    let (input, irx) = mpsc::unbounded_channel::<Msg>();
    let irx = std::sync::Arc::new(tokio::sync::Mutex::new(irx));
    let handle = run_thread(on, move |mut stop| async move {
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
                    let (c, irx) = (conn.clone(), irx.clone());
                    let sender = tokio::spawn(async move {
                        let mut irx = irx.lock().await;
                        while irx.try_recv().is_ok() {} // drop input made while disconnected
                        let mut tx = None;
                        while let Some(m) = irx.recv().await {
                            if tx.is_none() { tx = c.open_uni().await.ok(); }
                            let Some(t) = tx.as_mut() else { break };
                            if onedesk_net::send(t, &m).await.is_err() { break; }
                        }
                    });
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
                    sender.abort();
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
    });
    Ok((handle, input))
}

#[derive(Debug, Clone)]
pub struct MonitorInfo { pub name: String, pub width: u32, pub height: u32, pub primary: bool }

/// Monitors that can be shown, in the order `start_host` indexes them.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn monitors() -> Vec<MonitorInfo> {
    xcap::Monitor::all().unwrap_or_default().iter().enumerate().map(|(i, m)| MonitorInfo {
        name: m.friendly_name().unwrap_or_else(|_| format!("Screen {}", i + 1)),
        width: m.width().unwrap_or(0), height: m.height().unwrap_or(0), primary: m.is_primary().unwrap_or(false),
    }).collect()
}

/// Injects a viewer's input on its own thread (the backend is not Send). Dropping the sender releases everything.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn controller(area: (i32, i32, u32, u32)) -> std::sync::mpsc::Sender<Msg> {
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    std::thread::spawn(move || {
        let Ok(mut inj) = onedesk_input::Injector::new() else { return };
        inj.set_area(area.0, area.1, area.2, area.3);
        for m in rx { inj.apply(&m); }
        inj.release_all();
    });
    tx
}

/// Capture one monitor as RGB, downscaled so it is at most `max_w` wide. Both sides are even (H.264 needs that).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn grab_rgb(mon: &xcap::Monitor, max_w: u32) -> Result<(Vec<u8>, usize, usize), String> {
    let img = mon.capture_image().map_err(|e| e.to_string())?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let raw = img.into_raw(); // RGBA
    let f = ((w as u32 + max_w - 1) / max_w).max(1) as usize; // integer box-downscale factor
    let (ow, oh) = ((w / f) & !1, (h / f) & !1);
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh { for x in 0..ow {
        let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
        for dy in 0..f { for dx in 0..f { let i = ((y * f + dy) * w + (x * f + dx)) * 4; r += raw[i] as u32; g += raw[i + 1] as u32; b += raw[i + 2] as u32; } }
        let n = (f * f) as u32; rgb.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
    } }
    Ok((rgb, ow, oh))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn jpeg(rgb: &[u8], w: usize, h: usize, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality).encode(rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Stream one monitor (`None` = primary) to any paired device that connects.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_host(bind: &str, fps: u32, monitor: Option<usize>, allow_control: bool, h264: bool, on: On) -> Result<Handle, String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let bind: std::net::SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let trust = Trust::pinned(peers);
        let ep = quic::endpoint(&id, trust.clone(), bind)?;
        let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
        let mut all = xcap::Monitor::all().map_err(|e| e.to_string())?;
        if all.is_empty() { return Err("no screen found".into()); }
        let at = monitor.filter(|i| *i < all.len()).or_else(|| all.iter().position(|m| m.is_primary().unwrap_or(false))).unwrap_or(0);
        let mon = all.swap_remove(at);
        let area = (mon.x().unwrap_or(0), mon.y().unwrap_or(0), mon.width().unwrap_or(1920), mon.height().unwrap_or(1080));
        grab_rgb(&mon, 1920)?; // fail early (e.g. screen-capture permission denied on macOS)
        let _ad = discovery::advertise("screen", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        on2("listening", "");
        let frame_time = Duration::from_millis(1000 / fps.clamp(1, 30) as u64);
        loop {
            let inc = tokio::select! { i = ep.accept() => match i { Some(i) => i, None => break }, _ = stop.changed() => break };
            trust.set(store::peers());
            let Ok(conn) = inc.await else { continue };
            let Ok(mut tx) = conn.open_uni().await else { continue };
            on2("connected", &conn.remote_address().ip().to_string());
            let control = allow_control.then(|| {
                let (c, inj) = (conn.clone(), controller(area));
                tokio::spawn(async move {
                    let Ok(mut rx) = c.accept_uni().await else { return };
                    while let Ok(m) = onedesk_net::recv(&mut rx).await { if is_input(&m) && inj.send(m).is_err() { break; } }
                })
            });
            // A new encoder per viewer, so the stream starts with a keyframe.
            let mut video = if h264 { match crate::video::H264::new(fps) { Ok(v) => Some(v), Err(e) => { on2("error", &e); break } } } else { None };
            let mut last: (Vec<u8>, std::time::Instant) = (vec![], std::time::Instant::now());
            loop {
                let t = std::time::Instant::now();
                if *stop.borrow() { break; }
                let (rgb, w, h) = match grab_rgb(&mon, 1920) { Ok(f) => f, Err(e) => { on2("error", &e); break } };
                // A still screen is not resent (except a slow refresh).
                if rgb != last.0 || last.1.elapsed() > Duration::from_secs(2) {
                    let data = match video.as_mut() { Some(v) => v.encode(&rgb, w, h), None => jpeg(&rgb, w, h, 60) };
                    let data = match data { Ok(d) => d, Err(e) => { on2("error", &e); break } };
                    if !data.is_empty() {
                        let mut msg = (data.len() as u32).to_be_bytes().to_vec(); msg.extend_from_slice(&data);
                        let sent = tokio::select! { r = tx.write_all(&msg) => r.is_ok(), _ = conn.closed() => false, _ = stop.changed() => false };
                        if !sent { break; }
                        last = (rgb, std::time::Instant::now());
                    }
                }
                if conn.close_reason().is_some() { break; }
                // Always sleep a little: the network driver shares this thread, and capture/encode never yield.
                tokio::time::sleep(frame_time.saturating_sub(t.elapsed()).max(Duration::from_millis(5))).await;
            }
            conn.close(0u32.into(), b"");
            if let Some(c) = control { c.abort(); }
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
    fn screen_frames_arrive_as_jpeg() { stream(false) }
    #[test] #[ignore]
    fn screen_frames_arrive_as_h264() { stream(true) }

    fn stream(h264: bool) {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("onedesk-test-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &d);
        store::add_peer(store::identity().unwrap().fp, "self").unwrap(); // one identity plays both roles
        let quiet: On = Arc::new(|_, _| {});
        let _host = start_host(if h264 { "127.0.0.1:24862" } else { "127.0.0.1:24861" }, 10, None, false, h264, quiet.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let got: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
        let g2 = got.clone();
        let _view = start_view(if h264 { "127.0.0.1:24862" } else { "127.0.0.1:24861" }, quiet, Arc::new(move |f| g2.lock().unwrap().push(f))).unwrap();
        for _ in 0..200 { if got.lock().unwrap().len() >= 3 { break; } std::thread::sleep(Duration::from_millis(100)); }
        let frames = got.lock().unwrap();
        assert!(frames.len() >= 3, "got {} frames", frames.len());
        if h264 { assert_eq!(&frames[0][..4], &[0, 0, 0, 1]); } else { assert_eq!(&frames[0][..2], &[0xFF, 0xD8]); }
        println!("frame bytes: {}", frames[0].len());
        let _ = std::fs::remove_dir_all(d);
    }
}
