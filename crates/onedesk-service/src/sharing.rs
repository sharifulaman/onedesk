//! Keyboard/mouse sharing between two paired PCs, usable from the CLI and the app.
//! `start_host` runs on the PC whose keyboard/mouse is shared; `start_client` on the PC that receives.
//! Each runs on its own thread (the input backends are not Send) and is stopped by dropping/stopping the Handle.
use crate::{discovery, store};
use onedesk_core::{Action, Focus, Neighbor, Router, Side};
use onedesk_input::{rdev::{EventType as E, Key}, to_msg};
use onedesk_net::quic::{self, Trust};
use onedesk_proto::{Msg, Os, ScreenInfo, PROTOCOL_VERSION};
use std::{sync::{Mutex, Once}, time::{Duration, Instant}};
use crate::{clipboard::Clip, task::{run_thread, On}};
use tokio::sync::mpsc;

const CLIENT_ID: u32 = 1;

struct Shared { router: Option<Router>, tx: Option<mpsc::UnboundedSender<Msg>> }
// The OS-level grab cannot be torn down, so it is started once per process and made a no-op when not hosting.
static SHARED: Mutex<Shared> = Mutex::new(Shared { router: None, tx: None });
static GRAB: Once = Once::new();

fn this_os() -> Os {
    if cfg!(target_os = "macos") { Os::MacOs } else if cfg!(target_os = "linux") { Os::Linux } else { Os::Windows }
}

fn hello(w: f64, h: f64) -> Msg {
    Msg::Hello { version: PROTOCOL_VERSION, device_id: uuid::Uuid::new_v4(), name: store::device_name(), os: this_os(),
        screens: vec![ScreenInfo { width: w as u32, height: h as u32, x: 0, y: 0, primary: true }] }
}

pub fn parse_side(s: &str) -> Side {
    match s { "left" => Side::Left, "top" => Side::Top, "bottom" => Side::Bottom, _ => Side::Right }
}

fn start_grab() {
    GRAB.call_once(|| { std::thread::spawn(|| {
        let (hw, hh) = onedesk_input::display_size();
        let t0 = Instant::now();
        let mut en = match onedesk_input::new_enigo() { Ok(e) => e, Err(e) => { eprintln!("input backend unavailable: {e}"); return } };
        let (mut ctrl, mut alt) = (false, false); let mut seq = 0u32;
        let mut last = None;
        let res = onedesk_input::grab(move |ev| {
            match ev { E::KeyPress(Key::ControlLeft | Key::ControlRight) => ctrl = true, E::KeyRelease(Key::ControlLeft | Key::ControlRight) => ctrl = false,
                       E::KeyPress(Key::Alt | Key::AltGr) => alt = true, E::KeyRelease(Key::Alt | Key::AltGr) => alt = false, _ => {} }
            let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            let Shared { router, tx } = &mut *g;
            let (Some(r), Some(tx)) = (router.as_mut(), tx.as_ref()) else { return false };
            if ctrl && alt && matches!(ev, E::KeyPress(Key::Escape)) { // emergency exit
                if r.focus != Focus::Local { let _ = tx.send(Msg::Leave); }
                r.force_local(); return true;
            }
            let now = t0.elapsed().as_millis() as u64;
            match r.focus.clone() {
                Focus::Local => {
                    if let E::MouseMove { x, y } = ev {
                        if let Action::SwitchTo(_, m) = r.local_move(*x, *y, now) {
                            let _ = tx.send(m);
                            onedesk_input::warp(&mut en, hw / 2.0, hh / 2.0); last = Some((hw / 2.0, hh / 2.0));
                            return true;
                        }
                    }
                    false
                }
                Focus::Remote { .. } => {
                    if let E::MouseMove { x, y } = ev {
                        let (cx, cy) = (hw / 2.0, hh / 2.0);
                        if (*x - cx).abs() < 1.0 && (*y - cy).abs() < 1.0 { return true; }
                        let (dx, dy) = ((*x - cx) as i32, (*y - cy) as i32);
                        match r.remote_move(dx, dy) {
                            Action::Send(..) => { seq = seq.wrapping_add(1); if let Some(m) = r.remote_norm(seq) { let _ = tx.send(m); } }
                            Action::ReturnLocal(_, m) => {
                                let _ = tx.send(m);
                                if let Some((px, py)) = r.return_pos.take() { onedesk_input::warp(&mut en, px, py); }
                                return true;
                            }
                            _ => {}
                        }
                        onedesk_input::warp(&mut en, cx, cy);
                    } else if let Some(m) = to_msg(ev, &mut last) {
                        if let Action::Send(_, m) = r.forward(m) { let _ = tx.send(m); }
                    }
                    true
                }
            }
        });
        eprintln!("input grab ended: {res:?}");
    }); });
}

/// Share this PC's keyboard and mouse with a paired PC sitting on `side` of this screen.
pub fn start_host(bind: &str, side: Side, clipboard: bool, on: On) -> Result<crate::task::Handle, String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let bind: std::net::SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    start_grab();
    let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let ep = quic::endpoint(&id, Trust::pinned(peers), bind)?;
        let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
        let _ad = discovery::advertise("host", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        let (hw, hh) = onedesk_input::display_size();
        on2("listening", "");
        let r = async {
            loop {
                let inc = tokio::select! { i = ep.accept() => match i { Some(i) => i, None => return }, _ = stop.changed() => return };
                let Ok(conn) = inc.await else { continue };
                let Ok((mut tx_s, mut rx_s)) = conn.accept_bi().await else { continue };
                let Ok(Msg::Hello { name, screens, .. }) = onedesk_net::recv(&mut rx_s).await else { continue };
                let Some(sc) = screens.first() else { continue };
                if onedesk_net::send(&mut tx_s, &hello(hw, hh)).await.is_err() { continue; }
                let (tx, mut rx) = mpsc::unbounded_channel();
                { let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                  g.router = Some(Router::new(hw, hh, vec![Neighbor { id: CLIENT_ID, side, width: sc.width as f64, height: sc.height as f64 }], 150));
                  g.tx = Some(tx); }
                on2("connected", &name);
                let mut clip = Clip::new(clipboard);
                let mut tick = tokio::time::interval(Duration::from_millis(500));
                let (rtx, mut rrx) = mpsc::unbounded_channel();
                let reader = tokio::spawn(async move { while let Ok(m) = onedesk_net::recv(&mut rx_s).await { if rtx.send(m).is_err() { break; } } });
                loop {
                    tokio::select! {
                        _ = tick.tick() => if let Some(m) = clip.outgoing(&on2) { if onedesk_net::send(&mut tx_s, &m).await.is_err() { break; } },
                        m = rrx.recv() => match m { Some(m) => { clip.incoming(&m, &on2); }, None => break },
                        m = rx.recv() => {
                            let Some(m) = m else { break };
                            if let Msg::MouseAbs { .. } = m {
                                if let Ok(b) = onedesk_proto::encode(&m) { let _ = conn.send_datagram(b.into()); }
                            } else if onedesk_net::send(&mut tx_s, &m).await.is_err() { break; }
                        }
                        _ = conn.closed() => break,
                        _ = stop.changed() => break,
                    }
                }
                reader.abort();
                { let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner()); g.router = None; g.tx = None; }
                conn.close(0u32.into(), b"");
                if *stop.borrow() { return; }
                on2("listening", "");
            }
        }.await;
        { let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner()); g.router = None; g.tx = None; }
        ep.close(0u32.into(), b"");
        Ok(r)
    }))
}

/// Receive a paired PC's keyboard/mouse on this PC. `addr` empty/"auto" finds the host on the network.
pub fn start_client(addr: &str, clipboard: bool, on: On) -> Result<crate::task::Handle, String> {
    let peers = store::peers();
    if peers.is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let auto = addr.trim().is_empty() || addr == "auto";
    let fixed: Option<std::net::SocketAddr> = if auto { None } else { Some(addr.parse().map_err(|e| format!("bad address: {e}"))?) };
        let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let ep = quic::endpoint(&id, Trust::pinned(peers), "0.0.0.0:0".parse().unwrap())?;
        let mut inj = onedesk_input::Injector::new()?;
        let (w, h) = onedesk_input::display_size();
        let mut backoff = 1u64;
        'outer: loop {
            if *stop.borrow() { break; }
            on2("searching", "");
            let cands = match fixed { Some(a) => vec![a], None => tokio::select! {
                f = discovery::find_async("host", None, Duration::from_secs(3)) => f, _ = stop.changed() => break 'outer } };
            let mut dialled = None;
            for a in cands {
                match tokio::time::timeout(Duration::from_secs(4), quic::dial(&ep, a)).await { Ok(Ok(c)) => { dialled = Some(c); break } _ => {} }
            }
            if let Some(conn) = dialled {
                backoff = 1;
                if let Ok((mut tx, mut rx)) = conn.open_bi().await {
                    if onedesk_net::send(&mut tx, &hello(w, h)).await.is_ok() {
                        if let Ok(Msg::Hello { name, .. }) = onedesk_net::recv(&mut rx).await {
                            on2("connected", &name);
                            let (mtx, mut mrx) = mpsc::unbounded_channel();
                            let reader = tokio::spawn(async move { while let Ok(m) = onedesk_net::recv(&mut rx).await { if mtx.send(m).is_err() { break; } } });
                            let mut clip = Clip::new(clipboard);
                            let mut tick = tokio::time::interval(Duration::from_millis(500));
                            loop {
                                tokio::select! {
                                    _ = tick.tick() => if let Some(m) = clip.outgoing(&on2) { if onedesk_net::send(&mut tx, &m).await.is_err() { break; } },
                                    m = mrx.recv() => match m { Some(m) => { if !clip.incoming(&m, &on2) { inj.apply(&m) } }, None => break },
                                    d = conn.read_datagram() => match d { Ok(b) => if let Ok(m) = onedesk_proto::decode(&b) { inj.apply(&m) }, Err(_) => break },
                                    _ = stop.changed() => break,
                                }
                            }
                            reader.abort();
                        }
                    }
                }
                inj.release_all();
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
