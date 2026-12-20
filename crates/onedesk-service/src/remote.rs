//! "Phone as remote" (spec F23): this device sends mouse/keyboard events to a paired PC running `onedesk receive`.
use crate::store;
use onedesk_net::quic::{self, Trust};
use onedesk_proto::{Button, KeyCode, Modifiers, Msg, Os, ScreenInfo, PROTOCOL_VERSION};

pub struct Remote { ep: quinn::Endpoint, conn: quinn::Connection, tx: quinn::SendStream }

impl Remote {
    pub async fn connect(target: &str, os: Os) -> Result<Self, String> {
        let id = store::identity()?;
        let peers = store::peers();
        if peers.is_empty() { return Err("not paired with any device yet".into()); }
        let ep = quic::endpoint(&id, Trust::pinned(peers), "0.0.0.0:0".parse().unwrap())?;
        // Empty / "auto": find a PC running `onedesk receive` on the LAN.
        let cands: Vec<std::net::SocketAddr> = if target.trim().is_empty() || target == "auto" {
            let f = crate::discovery::find_async("recv", None, std::time::Duration::from_secs(4)).await;
            if f.is_empty() { return Err("No PC found nearby. Is `onedesk receive` running on the same Wi-Fi? (You can also enter its address.)".into()); }
            f
        } else { vec![target.parse().map_err(|e| format!("bad address '{target}': {e}"))?] };
        let mut conn = None; let mut last = String::new();
        for a in cands {
            match tokio::time::timeout(std::time::Duration::from_secs(4), quic::dial(&ep, a)).await {
                Ok(Ok(c)) => { conn = Some(c); break } Ok(Err(e)) => last = e, Err(_) => last = "timed out".into(),
            }
        }
        let conn = conn.ok_or_else(|| format!("could not connect (is it paired, and is `onedesk receive` running?): {last}"))?;
        let (mut tx, _rx) = conn.open_bi().await.map_err(|e| e.to_string())?;
        onedesk_net::send(&mut tx, &Msg::Hello { version: PROTOCOL_VERSION, device_id: uuid::Uuid::new_v4(), name: "remote".into(), os,
            screens: vec![ScreenInfo { width: 0, height: 0, x: 0, y: 0, primary: true }] }).await.map_err(|e| e.to_string())?;
        Ok(Self { ep, conn, tx })
    }
    /// Relative motion goes as an unreliable datagram: a lost delta is just a tiny lost movement.
    pub fn move_rel(&self, dx: i32, dy: i32) {
        if let Ok(b) = onedesk_proto::encode(&Msg::MouseMove { dx, dy }) { let _ = self.conn.send_datagram(b.into()); }
    }
    async fn reliable(&mut self, m: Msg) -> Result<(), String> { onedesk_net::send(&mut self.tx, &m).await.map_err(|e| e.to_string()) }
    pub async fn button(&mut self, b: Button, down: bool) -> Result<(), String> { self.reliable(Msg::MouseButton { button: b, down }).await }
    pub async fn scroll(&mut self, dy: f32) -> Result<(), String> { self.reliable(Msg::Scroll { dx: 0.0, dy }).await }
    pub async fn key(&mut self, hid: u16, down: bool) -> Result<(), String> { self.reliable(Msg::Key { code: KeyCode(hid), down, mods: Modifiers(0) }).await }
    pub fn is_open(&self) -> bool { self.conn.close_reason().is_none() }
    pub fn rtt_ms(&self) -> u64 { self.conn.rtt().as_millis() as u64 }
    pub fn close(&self) { self.conn.close(0u32.into(), b"bye"); self.ep.close(0u32.into(), b""); }
}

/// The other side of "phone as remote": let paired phones control this PC until the handle is dropped.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_receive(bind: &str, on: crate::task::On) -> Result<crate::task::Handle, String> {
    if store::peers().is_empty() { return Err("No paired devices yet. Pair a device first.".into()); }
    let id = store::identity()?;
    let bind: std::net::SocketAddr = bind.parse().map_err(|e| format!("bad address: {e}"))?;
    let on2 = on.clone();
    Ok(crate::task::run_thread(on, move |mut stop| async move {
        let trust = Trust::pinned(store::peers());
        let ep = quic::endpoint(&id, trust.clone(), bind)?;
        let _ad = crate::discovery::advertise("recv", ep.local_addr().map(|a| a.port()).unwrap_or(0), None).map_err(|e| eprintln!("discovery unavailable: {e}")).ok();
        let mut inj = onedesk_input::Injector::new()?;
        on2("listening", "");
        loop {
            let inc = tokio::select! { i = ep.accept() => match i { Some(i) => i, None => break }, _ = stop.changed() => break };
            trust.set(store::peers());
            let serve = async {
                let Ok(conn) = inc.await else { return };
                let Ok((_tx, mut rx)) = conn.accept_bi().await else { return };
                let Ok(Msg::Hello { .. }) = onedesk_net::recv(&mut rx).await else { return };
                let phone = quic::peer_fingerprint(&conn).and_then(|fp| store::peers_labelled().into_iter().find(|p| p.0 == fp)).map_or_else(String::new, |p| p.1);
                on2("connected", &phone);
                // recv() is not cancel-safe, so the stream is read in its own task.
                let (mtx, mut mrx) = tokio::sync::mpsc::unbounded_channel();
                let reader = tokio::spawn(async move { while let Ok(m) = onedesk_net::recv(&mut rx).await { if mtx.send(m).is_err() { break; } } });
                loop {
                    tokio::select! {
                        m = mrx.recv() => match m { Some(m) => inj.apply(&m), None => break },
                        d = conn.read_datagram() => match d { Ok(b) => if let Ok(m) = onedesk_proto::decode(&b) { inj.apply(&m) }, Err(_) => break },
                    }
                }
                reader.abort();
                on2("listening", "");
            };
            let stopped = tokio::select! { _ = serve => false, _ = stop.changed() => true };
            inj.release_all();
            if stopped { break; }
        }
        ep.close(0u32.into(), b"");
        Ok(())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use onedesk_net::quic::{endpoint, Identity};

    #[tokio::test] #[ignore] // needs working multicast: `cargo test -p onedesk-service -- --ignored`
    async fn connect_without_address_finds_receiver() {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("onedesk-auto-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &dir);
        let me = store::identity().unwrap();
        let pc = Identity::generate("pc").unwrap();
        store::add_peer(pc.fp, "pc").unwrap();
        let ep = endpoint(&pc, Trust::pinned([me.fp]), "0.0.0.0:0".parse().unwrap()).unwrap();
        let _ad = crate::discovery::advertise("recv", ep.local_addr().unwrap().port(), None).unwrap();
        let srv = tokio::spawn({ let ep = ep.clone(); async move { let c = ep.accept().await.unwrap().await.unwrap(); let _ = c.accept_bi().await; c } });
        let r = Remote::connect("", Os::Android).await.expect("auto-discovery should find the receiver");
        assert!(r.is_open()); let _c = srv.await.unwrap();
        r.close(); ep.close(0u32.into(), b"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn remote_events_arrive_stream_and_datagram() {
        let _g = crate::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Receiver = a plain pinned QUIC endpoint standing in for `onedesk receive`.
        let dir = std::env::temp_dir().join(format!("onedesk-remote-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ONEDESK_DIR", &dir);
        let me = store::identity().unwrap();
        let pc = Identity::generate("pc").unwrap();
        store::add_peer(pc.fp, "pc").unwrap();
        let ep = endpoint(&pc, Trust::pinned([me.fp]), "127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = ep.local_addr().unwrap();
        let srv = tokio::spawn({ let ep = ep.clone(); async move {
            let c = ep.accept().await.unwrap().await.unwrap();
            let (_t, mut rx) = c.accept_bi().await.unwrap();
            let mut got = vec![onedesk_net::recv(&mut rx).await.unwrap()]; // Hello
            let d = onedesk_proto::decode(&c.read_datagram().await.unwrap()).unwrap();
            for _ in 0..2 { got.push(onedesk_net::recv(&mut rx).await.unwrap()); }
            (got, d)
        }});
        let mut r = Remote::connect(&addr.to_string(), Os::Android).await.unwrap();
        r.move_rel(5, -3); r.button(Button::Left, true).await.unwrap(); r.key(0x04, true).await.unwrap();
        let (got, d) = srv.await.unwrap();
        assert!(matches!(got[0], Msg::Hello { os: Os::Android, .. }));
        assert_eq!(d, Msg::MouseMove { dx: 5, dy: -3 });
        assert_eq!(got[1], Msg::MouseButton { button: Button::Left, down: true });
        assert_eq!(got[2], Msg::Key { code: KeyCode(0x04), down: true, mods: Modifiers(0) });
        r.close(); ep.close(0u32.into(), b"");
        let _ = std::fs::remove_dir_all(dir);
    }
}
