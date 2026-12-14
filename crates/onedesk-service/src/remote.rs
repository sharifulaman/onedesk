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
        let addr = target.parse().map_err(|e| format!("bad address '{target}': {e}"))?;
        let ep = quic::endpoint(&id, Trust::pinned(peers), "0.0.0.0:0".parse().unwrap())?;
        let conn = quic::dial(&ep, addr).await.map_err(|e| format!("could not connect (is it paired, and is `onedesk receive` running?): {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use onedesk_net::quic::{endpoint, Identity};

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
