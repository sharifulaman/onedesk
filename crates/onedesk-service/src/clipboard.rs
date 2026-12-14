//! Text clipboard sync over an existing sharing connection (both directions, last writer wins).
//! Text only, capped at 1 MB. Anything copied on either PC (including passwords) is sent to the paired PC while sharing runs.
use crate::task::On;
use onedesk_proto::{ClipKind, Msg};

const MAX: usize = 1_000_000;

pub struct Clip { cb: Option<arboard::Clipboard>, last: String }

impl Clip {
    pub fn new(enabled: bool) -> Self {
        let mut cb = if enabled { arboard::Clipboard::new().ok() } else { None };
        // Whatever is on the clipboard when sharing starts is not sent; only later copies are.
        let last = cb.as_mut().and_then(|c| c.get_text().ok()).unwrap_or_default();
        Self { cb, last }
    }
    pub fn enabled(&self) -> bool { self.cb.is_some() }

    /// A message to send if the local clipboard text changed since we last looked.
    pub fn outgoing(&mut self, on: &On) -> Option<Msg> {
        let t = self.cb.as_mut()?.get_text().ok()?;
        if t.is_empty() || t == self.last || t.len() > MAX { return None; }
        self.last = t.clone();
        on("clip-out", &t);
        Some(Msg::ClipboardData { kind: ClipKind::Text, bytes: t.into_bytes() })
    }

    /// Apply a clipboard message from the peer. Returns true if it was a clipboard message.
    pub fn incoming(&mut self, m: &Msg, on: &On) -> bool {
        let Msg::ClipboardData { kind, bytes } = m else { return false };
        if !self.enabled() || !matches!(kind, ClipKind::Text) || bytes.len() > MAX { return true; }
        let Ok(t) = String::from_utf8(bytes.clone()) else { return true };
        if t.is_empty() || t == self.last { return true; }
        if self.cb.as_mut().map(|c| c.set_text(t.clone()).is_ok()).unwrap_or(false) { self.last = t.clone(); on("clip-in", &t); }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    // Needs a real desktop clipboard: `cargo test -p onedesk-service -- --ignored`
    #[test] #[ignore]
    fn outgoing_detects_copy_and_incoming_sets_it() {
        let log: Arc<Mutex<Vec<String>>> = Default::default();
        let l = log.clone();
        let on: On = Arc::new(move |s, d| l.lock().unwrap().push(format!("{s}:{d}")));
        let mut clip = Clip::new(true);
        assert!(clip.enabled());
        assert!(clip.outgoing(&on).is_none(), "existing clipboard must not be sent at start");
        let mut other = arboard::Clipboard::new().unwrap();
        other.set_text("copied here 123").unwrap();
        match clip.outgoing(&on) { Some(Msg::ClipboardData { bytes, .. }) => assert_eq!(bytes, b"copied here 123"), m => panic!("{m:?}") }
        assert!(clip.outgoing(&on).is_none(), "same text is not sent twice");
        assert!(clip.incoming(&Msg::ClipboardData { kind: ClipKind::Text, bytes: b"from peer".to_vec() }, &on));
        assert_eq!(other.get_text().unwrap(), "from peer");
        assert!(clip.outgoing(&on).is_none(), "applied text must not echo back");
        assert!(!clip.incoming(&Msg::Leave, &on));
        let off = Clip::new(false); assert!(!off.enabled());
        assert_eq!(*log.lock().unwrap(), vec!["clip-out:copied here 123", "clip-in:from peer"]);
    }
}
