//! onedesk pair-host [bind-addr]              show a one-time code; accept ONE pairing attempt
//! onedesk pair <code>                        find the device showing that code automatically
//! onedesk pair <addr> <code>                 ... or give its address
//! onedesk host <bind-addr> [--side left|right|top|bottom]   (side of the host the client sits on; default right)
//! onedesk client <host-addr>
//! onedesk receive <bind-addr>               let a paired phone control this PC
//! onedesk name [new name]                   show or set this device's name
//! onedesk nearby                             list OneDesk devices on this network
//! onedesk peers | onedesk unpair <fingerprint-prefix>
//! SAFETY: while the cursor is on the client, the host's keyboard/mouse are swallowed.
//! Emergency exit: press Ctrl+Alt+Esc on the host. Unencrypted, unauthenticated: trusted LAN only.
use onedesk_service::store;
use onedesk_net::quic::{self, Trust};
use onedesk_core::{Action, Focus, Neighbor, Router, Side};
use onedesk_input::{rdev::{EventType as E, Key}, to_msg};
use onedesk_proto::{Msg, Os, ScreenInfo, PROTOCOL_VERSION};
use std::{sync::{Arc, Mutex}, time::Instant};
use tokio::sync::mpsc;

const CLIENT_ID: u32 = 1;

struct Shared { router: Option<Router>, tx: Option<mpsc::UnboundedSender<Msg>> }

fn hello(name: &str, w: f64, h: f64) -> Msg {
    Msg::Hello { version: PROTOCOL_VERSION, device_id: uuid::Uuid::new_v4(), name: name.into(), os: Os::Windows,
        screens: vec![ScreenInfo { width: w as u32, height: h as u32, x: 0, y: 0, primary: true }] }
}

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("name") => { match a.get(2) { Some(_) => match store::set_device_name(&a[2..].join(" ")) { Ok(n) => println!("This device is now called \"{n}\""), Err(e) => eprintln!("error: {e}") }, None => println!("{}", store::device_name()) } return; }
        Some("nearby") => {
            let found = onedesk_service::discovery::scan_async(std::time::Duration::from_secs(3)).await;
            if found.is_empty() { println!("no OneDesk devices found on this network"); }
            let paired: Vec<String> = store::peers().iter().map(|f| store::hex(f)[..8].to_string()).collect();
            for n in found { println!("{:<24} {:<8} {}{}", n.name, n.kind, n.addr, if paired.contains(&n.id) { "  (paired)" } else { "" }); }
            return;
        }
        _ => {}
    }
    if a.get(1).map(|s| s.as_str()) == Some("peers") { if let Err(e) = peers_cmd() { eprintln!("error: {e}"); } return; }
    let default_addr = match a.get(1).map(|s| s.as_str()) { Some("pair-host") | Some("host") => Some("0.0.0.0:24800"), Some("receive") => Some("0.0.0.0:24801"), Some("client") => Some("auto"), _ => None };
    let mut a = a;
    if let Some(d) = default_addr { if a.len() == 2 || a[2].starts_with("--") { a.insert(2, d.to_string()); } }
    let (Some(mode), Some(addr)) = (a.get(1), a.get(2)) else { eprintln!("usage: onedesk host <addr> [--side right] | onedesk client <addr>"); return; };
    let side = match a.iter().position(|x| x == "--side").and_then(|i| a.get(i + 1)).map(|s| s.as_str()) {
        Some("left") => Side::Left, Some("top") => Side::Top, Some("bottom") => Side::Bottom, _ => Side::Right };
    let r = match mode.as_str() { "host" => host(addr, side).await, "client" => client(addr).await,
        "pair-host" => pair_host(addr).await, "receive" => receive(addr).await, "unpair" => unpair(addr), "pair" => match a.get(3) { Some(code) => pair_with(addr, code).await, None => pair_auto(addr).await }, _ => Err("mode must be host or client".into()) };
    if let Err(e) = r { eprintln!("error: {e}"); std::process::exit(1); }
}

async fn host(bind: &str, side: Side) -> Result<(), String> {
    let id = store::identity()?;
    let peers = store::peers();
    if peers.is_empty() { return Err("no paired devices: run `onedesk pair-host` / `onedesk pair` first".into()); }
    let ep = quic::endpoint(&id, Trust::pinned(peers), bind.parse().map_err(|e| format!("bad address: {e}"))?)?;
    let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
    let _ad = onedesk_service::discovery::advertise("host", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
    let (hw, hh) = onedesk_input::display_size();
    let shared = Arc::new(Mutex::new(Shared { router: None, tx: None }));
    let sh = shared.clone();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        let mut en = onedesk_input::new_enigo().expect("enigo");
        let (mut ctrl, mut alt) = (false, false); let mut seq = 0u32;
        let mut last = None;
        let res = onedesk_input::grab(move |ev| {
            match ev { E::KeyPress(Key::ControlLeft | Key::ControlRight) => ctrl = true, E::KeyRelease(Key::ControlLeft | Key::ControlRight) => ctrl = false,
                       E::KeyPress(Key::Alt | Key::AltGr) => alt = true, E::KeyRelease(Key::Alt | Key::AltGr) => alt = false, _ => {} }
            let mut g = sh.lock().unwrap();
            let Shared { router, tx } = &mut *g;
            let (Some(r), Some(tx)) = (router.as_mut(), tx.as_ref()) else { return false };
            // Emergency exit.
            if ctrl && alt && matches!(ev, E::KeyPress(Key::Escape)) {
                if r.focus != Focus::Local { let _ = tx.send(Msg::Leave); }
                r.force_local(); eprintln!("emergency exit: control returned to host"); return true;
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
                        if (*x - cx).abs() < 1.0 && (*y - cy).abs() < 1.0 { return true; } // echo of our own warp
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
    });
    println!("host {hw}x{hh} listening on {bind}; client sits on the {side:?}. Emergency exit: Ctrl+Alt+Esc");
    loop {
        let Some(inc) = ep.accept().await else { return Ok(()) };
        let Ok(conn) = inc.await else { continue }; // unpaired devices fail here
        let Ok((mut tx_s, mut rx_s)) = conn.accept_bi().await else { continue };
        println!("client connected: {}", conn.remote_address());
        let Ok(Msg::Hello { screens, .. }) = onedesk_net::recv(&mut rx_s).await else { continue };
        let Some(sc) = screens.first() else { continue };
        onedesk_net::send(&mut tx_s, &hello("host", hw, hh)).await.map_err(|e| e.to_string())?;
        let (tx, mut rx) = mpsc::unbounded_channel();
        {
            let mut g = shared.lock().unwrap();
            g.router = Some(Router::new(hw, hh, vec![Neighbor { id: CLIENT_ID, side, width: sc.width as f64, height: sc.height as f64 }], 150));
            g.tx = Some(tx);
        }
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
        loop {
            tokio::select! {
                _ = tick.tick() => println!("link rtt {} ms", conn.rtt().as_millis()),
                m = rx.recv() => {
                    let Some(m) = m else { break };
                    if let Msg::MouseAbs { .. } = m {
                        // Unreliable: a lost position is replaced by the next one. Ignore send errors.
                        if let Ok(b) = onedesk_proto::encode(&m) { let _ = conn.send_datagram(b.into()); }
                    } else if onedesk_net::send(&mut tx_s, &m).await.is_err() { break; }
                }
                _ = conn.closed() => break,
            }
        }
        println!("client gone");
        let mut g = shared.lock().unwrap(); g.router = None; g.tx = None; // grab passes everything through again
    }
}

async fn client(addr: &str) -> Result<(), String> {
    let auto = addr.is_empty() || addr == "auto";
    let id = store::identity()?;
    let peers = store::peers();
    if peers.is_empty() { return Err("no paired devices: run `onedesk pair` first".into()); }
    let fixed: Option<std::net::SocketAddr> = if auto { None } else { Some(addr.parse().map_err(|e| format!("bad address: {e}"))?) };
    let ep = quic::endpoint(&id, Trust::pinned(peers), "0.0.0.0:0".parse().unwrap())?;
    let mut backoff = 1u64;
    let mut inj = onedesk_input::Injector::new()?;
    let (w, h) = onedesk_input::display_size();
    loop {
        let cands = match fixed { Some(a) => vec![a], None => {
            let f = onedesk_service::discovery::find_async("host", None, std::time::Duration::from_secs(3)).await;
            if f.is_empty() { eprintln!("no host found nearby; retrying in {backoff}s"); }
            f
        } };
        let mut dialled = None; let mut derr = String::from("no host found");
        for a in cands {
            match tokio::time::timeout(std::time::Duration::from_secs(4), quic::dial(&ep, a)).await {
                Ok(Ok(c)) => { dialled = Some(c); break } Ok(Err(e)) => derr = e, Err(_) => derr = "timed out".into(),
            }
        }
        match dialled.ok_or(derr) {
            Ok(conn) => {
                backoff = 1; println!("connected to {}", conn.remote_address());
                if let Ok((mut tx, rx)) = conn.open_bi().await {
                    if onedesk_net::send(&mut tx, &hello("client", w, h)).await.is_ok() {
                        pump(&conn, rx, &mut inj).await;
                    }
                }
                let (k, b) = inj.held(); inj.release_all();
                println!("disconnected; released {k} keys, {b} buttons");
            }
            Err(e) => if fixed.is_some() { eprintln!("connect failed: {e}; retry in {backoff}s") },
        }
        tokio::time::sleep(std::time::Duration::from_secs(backoff)).await;
        backoff = (backoff * 2).min(30);
    }
}

/// One-time code, ONE attempt: any failure ends pairing, so a code can't be brute-forced online.
async fn pair_host(bind: &str) -> Result<(), String> {
    let (code, h) = onedesk_service::pair_host(bind, 120)?;
    println!("Pairing code: {} {}   (listening on {bind}, one attempt, 2 min)", &code[..3], &code[3..]);
    let (fp, name) = h.await.map_err(|e| e.to_string())??;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

/// `onedesk pair <code>`: find the device showing that code on the LAN automatically.
async fn pair_auto(code: &str) -> Result<(), String> {
    println!("looking for a device showing that code...");
    let (fp, name) = onedesk_service::pair_auto(code).await?;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

async fn pair_with(addr: &str, code: &str) -> Result<(), String> {
    let (fp, name) = onedesk_service::pair_with(addr, code).await?;
    println!("Paired with {name}. Fingerprint {}...", &store::hex(&fp)[..16]);
    Ok(())
}

fn peers_cmd() -> Result<(), String> {
    for (fp, label) in store::peers_labelled() { println!("{}  {}", store::hex(&fp), label); }
    Ok(())
}

/// Revoke a paired device by fingerprint prefix (>= 8 hex chars). Restart the host afterwards.
fn unpair(prefix: &str) -> Result<(), String> {
    if prefix.len() < 8 { return Err("give at least 8 hex characters of the fingerprint (see `onedesk peers`)".into()); }
    let m: Vec<_> = store::peers().into_iter().filter(|f| store::hex(f).starts_with(prefix)).collect();
    match m.as_slice() { [f] => { store::remove_peer(f)?; println!("Removed. Restart the host to apply."); Ok(()) }, [] => Err("no such peer".into()), _ => Err("ambiguous prefix".into()) }
}

/// Apply everything the peer sends (reliable stream + datagrams) until it disconnects.
/// recv() is not cancel-safe, so the stream is read in its own task and we select on a channel.
async fn pump(conn: &quinn::Connection, mut rx: quinn::RecvStream, inj: &mut onedesk_input::Injector) {
    let (mtx, mut mrx) = mpsc::unbounded_channel();
    let reader = tokio::spawn(async move { while let Ok(m) = onedesk_net::recv(&mut rx).await { if mtx.send(m).is_err() { break; } } });
    loop {
        tokio::select! {
            m = mrx.recv() => match m { Some(m) => inj.apply(&m), None => break },
            d = conn.read_datagram() => match d { Ok(b) => if let Ok(m) = onedesk_proto::decode(&b) { inj.apply(&m) }, Err(_) => break },
        }
    }
    reader.abort();
}

/// `onedesk receive <bind>`: this PC is controlled by a paired phone (touchpad/keyboard).
async fn receive(bind: &str) -> Result<(), String> {
    let id = store::identity()?;
    let peers = store::peers();
    if peers.is_empty() { return Err("no paired devices: pair the phone first (`onedesk pair-host`)".into()); }
    let ep = quic::endpoint(&id, Trust::pinned(peers), bind.parse().map_err(|e| format!("bad address: {e}"))?)?;
    let _ad = onedesk_service::discovery::advertise("recv", ep.local_addr().map(|a| a.port()).unwrap_or(0), None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
    let mut inj = onedesk_input::Injector::new()?;
    println!("receiving on {bind}: paired phones can now control this PC (close this window to stop)");
    while let Some(inc) = ep.accept().await {
        let Ok(conn) = inc.await else { continue };
        let Ok((_tx, mut rx)) = conn.accept_bi().await else { continue };
        let Ok(Msg::Hello { name, .. }) = onedesk_net::recv(&mut rx).await else { continue };
        println!("{name} connected: {}", conn.remote_address());
        pump(&conn, rx, &mut inj).await;
        let (k, b) = inj.held(); inj.release_all();
        println!("{name} left; released {k} keys, {b} buttons");
    }
    Ok(())
}
