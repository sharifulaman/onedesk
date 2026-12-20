//! Keyboard/mouse sharing between paired PCs, usable from the CLI and the app.
//! `start_host` runs on the PC whose keyboard/mouse is shared (up to four PCs, one per screen edge);
//! `start_client` runs on each PC that receives.
//! Each runs on its own thread (the input backends are not Send) and is stopped by dropping the Handle.
use crate::{clipboard::Clip, discovery, store, task::{run_thread, Handle, On}};
use onedesk_core::{Action, Focus, Neighbor, Rect, Router, Side};
use onedesk_input::{keys, rdev::{EventType as E, Key}, to_msg};
use onedesk_net::{pairing::Fingerprint, quic::{self, Trust}};
use onedesk_proto::{Msg, Os, ScreenInfo, PROTOCOL_VERSION};
use std::{collections::{BTreeMap, HashSet}, sync::{Mutex, Once}, time::{Duration, Instant}};
use tokio::sync::mpsc;

#[derive(Clone, Debug)]
pub struct HostOpts {
    /// Edge for devices that have no entry in `layout`.
    pub side: Side,
    pub layout: Vec<(Fingerprint, Side)>,
    pub delay_ms: u64,
    pub ctrl_to_cross: bool,
    pub clipboard: bool,
    pub pause_fullscreen: bool,
}
impl Default for HostOpts {
    fn default() -> Self { Self { side: Side::Right, layout: vec![], delay_ms: 150, ctrl_to_cross: false, clipboard: true, pause_fullscreen: true } }
}

struct Session { router: Router, txs: BTreeMap<u32, mpsc::UnboundedSender<Msg>>, on: On, opts: HostOpts, paused: bool, generation: u64 }
// The OS-level grab cannot be torn down, so it is started once per process and made a no-op when not hosting.
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static GRAB: Once = Once::new();

fn session() -> std::sync::MutexGuard<'static, Option<Session>> { SESSION.lock().unwrap_or_else(|e| e.into_inner()) }

impl Session {
    fn send(&self, id: u32, m: Msg) { if let Some(tx) = self.txs.get(&id) { let _ = tx.send(m); } }
    fn go_home(&mut self) {
        if let Focus::Remote { id, .. } = self.router.focus { self.send(id, Msg::Leave); }
        self.router.force_local();
    }
}

fn this_os() -> Os {
    if cfg!(target_os = "macos") { Os::MacOs } else if cfg!(target_os = "linux") { Os::Linux } else { Os::Windows }
}

fn hello(w: f64, h: f64) -> Msg {
    Msg::Hello { version: PROTOCOL_VERSION, device_id: uuid::Uuid::new_v4(), name: store::device_name(), os: this_os(),
        screens: vec![ScreenInfo { width: w as u32, height: h as u32, x: 0, y: 0, primary: true }] }
}

pub fn parse_side(s: &str) -> Side {
    match s.to_ascii_lowercase().as_str() { "left" => Side::Left, "top" => Side::Top, "bottom" => Side::Bottom, _ => Side::Right }
}

/// A full-screen game or presentation is in front (Windows only).
fn fullscreen_app() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
        let mut s = 0;
        return SHQueryUserNotificationState(&mut s) == 0 && (s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE);
    }
    #[cfg(not(windows))]
    false
}

fn digit(k: Key) -> Option<usize> {
    [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].iter().position(|d| *d == k).map(|i| i + 1)
}

const MODIFIERS: [Key; 8] = [Key::ControlLeft, Key::ControlRight, Key::ShiftLeft, Key::ShiftRight, Key::Alt, Key::AltGr, Key::MetaLeft, Key::MetaRight];

/// Keys pressed here before the cursor left must be released here, or they stick on this PC.
fn release_here(en: &mut onedesk_input::Enigo, held: &HashSet<Key>) {
    for k in held { if let Some(raw) = keys::from_rdev(*k).and_then(keys::native) { onedesk_input::release_raw(en, raw); } }
}

fn start_grab() {
    GRAB.call_once(|| { std::thread::spawn(|| {
        let (hw, hh) = onedesk_input::display_size();
        let t0 = Instant::now();
        let mut en = match onedesk_input::new_enigo() { Ok(e) => e, Err(e) => { eprintln!("input backend unavailable: {e}"); return } };
        let mut held: HashSet<Key> = HashSet::new(); // modifiers physically down
        let (mut seq, mut last) = (0u32, None);
        let res = onedesk_input::grab(move |ev| {
            match ev { E::KeyPress(k) if MODIFIERS.contains(k) => { held.insert(*k); } E::KeyRelease(k) => { held.remove(k); } _ => {} }
            let ctrl = held.contains(&Key::ControlLeft) || held.contains(&Key::ControlRight);
            let alt = held.contains(&Key::Alt) || held.contains(&Key::AltGr);
            let mut g = session();
            let Some(s) = g.as_mut() else { return false };
            if s.txs.is_empty() { return false; }
            let (cx, cy) = (hw / 2.0, hh / 2.0);

            if let (true, true, E::KeyPress(k)) = (ctrl, alt, ev) {
                match *k {
                    Key::Escape => { s.go_home(); return true; }
                    Key::KeyL => { s.router.locked = !s.router.locked; (s.on)(if s.router.locked { "locked" } else { "unlocked" }, ""); return true; }
                    Key::KeyP => { s.paused = !s.paused; if s.paused { s.go_home(); } (s.on)(if s.paused { "paused" } else { "resumed" }, ""); return true; }
                    k => if let Some(n) = digit(k) {
                        // 1 = this PC, 2.. = connected devices in the order they joined.
                        if n == 1 { s.go_home(); onedesk_input::warp(&mut en, cx, cy); return true; }
                        let Some(id) = s.txs.keys().nth(n - 2).copied() else { return true };
                        let was_local = s.router.focus == Focus::Local;
                        if let Some((old, new)) = s.router.jump(id) {
                            if let Some((o, m)) = old { s.send(o, m); }
                            s.send(new.0, new.1);
                            if was_local { release_here(&mut en, &held); onedesk_input::warp(&mut en, cx, cy); last = Some((cx, cy)); }
                        }
                        return true;
                    }
                }
            }

            match s.router.focus {
                Focus::Local => {
                    let E::MouseMove { x, y } = ev else { return false };
                    if s.paused { return false; }
                    if s.router.at_edge(*x, *y) && ((s.opts.ctrl_to_cross && !ctrl) || (s.opts.pause_fullscreen && fullscreen_app())) {
                        s.router.force_local(); // also restarts the switch delay
                        return false;
                    }
                    if let Action::SwitchTo(id, m) = s.router.local_move(*x, *y, t0.elapsed().as_millis() as u64) {
                        s.send(id, m);
                        release_here(&mut en, &held);
                        onedesk_input::warp(&mut en, cx, cy); last = Some((cx, cy));
                        return true;
                    }
                    false
                }
                Focus::Remote { id, .. } => {
                    if let E::MouseMove { x, y } = ev {
                        if (*x - cx).abs() < 1.0 && (*y - cy).abs() < 1.0 { return true; }
                        let (dx, dy) = ((*x - cx) as i32, (*y - cy) as i32);
                        match s.router.remote_move(dx, dy) {
                            Action::Send(..) => { seq = seq.wrapping_add(1); if let Some(m) = s.router.remote_norm(seq) { s.send(id, m); } }
                            Action::ReturnLocal(_, m) => {
                                s.send(id, m);
                                if let Some((px, py)) = s.router.return_pos.take() { onedesk_input::warp(&mut en, px, py); }
                                return true;
                            }
                            _ => {}
                        }
                        onedesk_input::warp(&mut en, cx, cy);
                    } else if let Some(m) = to_msg(ev, &mut last) {
                        if let Action::Send(id, m) = s.router.forward(m) { s.send(id, m); }
                    }
                    true
                }
            }
        });
        eprintln!("input grab ended: {res:?}");
    }); });
}

enum Event {
    Joined { conn: quinn::Connection, name: String, width: u32, height: u32, tx: quinn::SendStream, rx: quinn::RecvStream },
    Msg(u32, Msg),
    Left(u32),
}

/// Preferred edge if free, else any free edge.
fn pick_side(taken: &[Side], wanted: Side) -> Option<Side> {
    [wanted, Side::Right, Side::Left, Side::Bottom, Side::Top].into_iter().find(|s| !taken.contains(s))
}

struct Peer { name: String, fp: Fingerprint, conn: quinn::Connection }

fn names(p: &BTreeMap<u32, Peer>) -> String { p.values().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ") }

/// Share this PC's keyboard and mouse with paired PCs.
pub fn start_host(bind: &str, opts: HostOpts, on: On) -> Result<Handle, String> {
    if store::peers().is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let bind: std::net::SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    start_grab();
    let on2 = on.clone();
    Ok(run_thread(on, move |mut stop| async move {
        let trust = Trust::pinned(store::peers());
        let ep = quic::endpoint(&id, trust.clone(), bind)?;
        let port = ep.local_addr().map(|a| a.port()).unwrap_or(0);
        let _ad = discovery::advertise("host", port, None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        let (hw, hh) = onedesk_input::display_size();
        static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut router = Router::new(hw, hh, vec![], opts.delay_ms);
        router.set_screens(xcap::Monitor::all().unwrap_or_default().iter().filter_map(|m| Some(Rect { x: m.x().ok()? as f64, y: m.y().ok()? as f64, w: m.width().ok()? as f64, h: m.height().ok()? as f64 })).collect());
        *session() = Some(Session { router, txs: BTreeMap::new(), on: on2.clone(), opts: opts.clone(), paused: false, generation });
        on2("listening", "");
        let (etx, mut erx) = mpsc::unbounded_channel::<Event>();
        let mut peers: BTreeMap<u32, Peer> = BTreeMap::new();
        let mut next = 1u32;
        let mut clip = Clip::new(opts.clipboard);
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                inc = ep.accept() => {
                    let Some(inc) = inc else { break };
                    trust.set(store::peers());
                    let etx = etx.clone();
                    tokio::spawn(async move {
                        let Ok(conn) = inc.await else { return };
                        let Ok((mut tx, mut rx)) = conn.accept_bi().await else { return };
                        let Ok(Msg::Hello { name, screens, .. }) = onedesk_net::recv(&mut rx).await else { return };
                        let Some(sc) = screens.first() else { return };
                        if onedesk_net::send(&mut tx, &hello(hw, hh)).await.is_err() { return; }
                        let _ = etx.send(Event::Joined { conn, name, width: sc.width, height: sc.height, tx, rx });
                    });
                }
                ev = erx.recv() => match ev {
                    Some(Event::Joined { conn, name, width, height, mut tx, mut rx }) => {
                        let Some(fp) = quic::peer_fingerprint(&conn) else { continue };
                        // The same PC reconnecting replaces its old link.
                        let old: Vec<u32> = peers.iter().filter(|(_, p)| p.fp == fp).map(|(i, _)| *i).collect();
                        let wanted = opts.layout.iter().find(|(f, _)| *f == fp).map_or(opts.side, |l| l.1);
                        let (mtx, mut mrx) = mpsc::unbounded_channel::<Msg>();
                        let id = next;
                        {
                            let mut g = session();
                            let Some(s) = g.as_mut() else { break };
                            for i in &old { s.router.remove(*i); s.txs.remove(i); if let Some(p) = peers.remove(i) { p.conn.close(0u32.into(), b"replaced"); } }
                            let taken: Vec<Side> = s.router.neighbors.iter().map(|n| n.side).collect();
                            let Some(side) = pick_side(&taken, wanted) else { conn.close(0u32.into(), b"all screen edges are in use"); continue };
                            s.router.add(Neighbor { id, side, width: width.max(1) as f64, height: height.max(1) as f64 });
                            s.txs.insert(id, mtx);
                        }
                        next += 1;
                        let c = conn.clone();
                        tokio::spawn(async move {
                            while let Some(m) = mrx.recv().await {
                                if matches!(m, Msg::MouseAbs { .. }) {
                                    if let Ok(b) = onedesk_proto::encode(&m) { let _ = c.send_datagram(b.into()); }
                                } else if onedesk_net::send(&mut tx, &m).await.is_err() { c.close(0u32.into(), b""); break; }
                            }
                        });
                        let etx = etx.clone();
                        tokio::spawn(async move {
                            while let Ok(m) = onedesk_net::recv(&mut rx).await { if etx.send(Event::Msg(id, m)).is_err() { return; } }
                            let _ = etx.send(Event::Left(id));
                        });
                        peers.insert(id, Peer { name, fp, conn });
                        on2("connected", &names(&peers));
                    }
                    Some(Event::Msg(from, m)) => if clip.incoming(&m, &on2) && clip.enabled() {
                        // Pass one PC's copy on to the others.
                        if let Some(s) = session().as_ref() { for id in s.txs.keys().filter(|i| **i != from) { s.send(*id, m.clone()); } }
                    },
                    Some(Event::Left(id)) => if peers.remove(&id).is_some() {
                        if let Some(s) = session().as_mut() { s.router.remove(id); s.txs.remove(&id); }
                        if peers.is_empty() { on2("listening", "") } else { on2("connected", &names(&peers)) }
                    },
                    None => break,
                },
                _ = tick.tick() => if !peers.is_empty() {
                    if let Some(m) = clip.outgoing(&on2) {
                        if let Some(s) = session().as_ref() { for id in s.txs.keys() { s.send(*id, m.clone()); } }
                    }
                },
            }
        }
        {
            let mut g = session();
            // A newer session may already have replaced this one.
            if g.as_ref().map_or(false, |s| s.generation == generation) {
                if let Some(s) = g.as_mut() { s.go_home(); }
                *g = None;
            }
        }
        for p in peers.values() { p.conn.close(0u32.into(), b""); }
        ep.close(0u32.into(), b"");
        Ok(())
    }))
}

/// Receive a paired PC's keyboard/mouse on this PC. `addr` empty/"auto" finds the host on the network.
pub fn start_client(addr: &str, clipboard: bool, on: On) -> Result<Handle, String> {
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
                if let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(4), quic::dial(&ep, a)).await { dialled = Some(c); break }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides_are_shared_out() {
        assert_eq!(pick_side(&[], Side::Left), Some(Side::Left));
        assert_eq!(pick_side(&[Side::Left], Side::Left), Some(Side::Right));
        assert_eq!(pick_side(&[Side::Left, Side::Right, Side::Top, Side::Bottom], Side::Left), None);
        assert_eq!(digit(Key::Num3), Some(3));
        assert_eq!(digit(Key::Num0), None);
    }
}
