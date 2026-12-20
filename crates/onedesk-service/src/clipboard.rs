//! Clipboard sync over an existing sharing connection (both directions, last writer wins).
//! Text up to 1 MB and pictures up to 12 MB (sent as PNG). On Windows, entries that password managers
//! mark as private are never sent. macOS/Linux concealed markers are not detected yet.
use crate::task::On;
use onedesk_proto::{ClipKind, Msg};
use std::hash::{Hash, Hasher};

const MAX_TEXT: usize = 1_000_000;
const MAX_PNG: usize = 12 * 1024 * 1024;
const MAX_RGBA: usize = 64 * 1024 * 1024;

enum Item { Text(String), Image(usize, usize, Vec<u8>) }
impl Item {
    fn hash(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match self { Item::Text(t) => (0u8, t).hash(&mut h), Item::Image(w, ht, px) => (1u8, w, ht, px).hash(&mut h) }
        h.finish()
    }
}

#[cfg(windows)]
fn sequence() -> Option<u32> { clipboard_win::seq_num().map(|n| n.get()) }
#[cfg(not(windows))]
fn sequence() -> Option<u32> { None }

#[cfg(windows)]
fn is_secret() -> bool {
    let has = |name: &str| clipboard_win::register_format(name).map_or(false, |f| clipboard_win::is_format_avail(f.get()));
    if has("ExcludeClipboardContentFromMonitorProcessing") { return true; }
    // Present with value 0 = "keep this out of clipboard history".
    let Some(f) = clipboard_win::register_format("CanIncludeInClipboardHistory") else { return false };
    if !clipboard_win::is_format_avail(f.get()) { return false; }
    let Ok(_open) = clipboard_win::Clipboard::new_attempts(5) else { return true };
    let mut v = [0u8; 4];
    matches!(clipboard_win::raw::get(f.get(), &mut v), Ok(n) if n > 0 && v == [0; 4])
}
#[cfg(not(windows))]
fn is_secret() -> bool { false }

fn to_png(w: usize, h: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

fn from_png(b: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut r = png::Decoder::new(std::io::Cursor::new(b)).read_info().ok()?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if w.checked_mul(h)?.checked_mul(4)? > MAX_RGBA { return None; } // checked before allocating
    if r.info().color_type != png::ColorType::Rgba || r.info().bit_depth != png::BitDepth::Eight { return None; }
    let mut px = vec![0; r.output_buffer_size()?];
    r.next_frame(&mut px).ok()?;
    Some((w, h, px))
}

pub struct Clip { cb: Option<arboard::Clipboard>, last: u64, seq: Option<u32> }

impl Clip {
    pub fn new(enabled: bool) -> Self {
        let cb = if enabled { arboard::Clipboard::new().ok() } else { None };
        let mut c = Self { cb, last: 0, seq: sequence() };
        // Whatever is on the clipboard when sharing starts is not sent; only later copies are.
        c.last = c.read().map_or(0, |i| i.hash());
        c
    }
    pub fn enabled(&self) -> bool { self.cb.is_some() }

    fn read(&mut self) -> Option<Item> {
        let cb = self.cb.as_mut()?;
        if let Ok(t) = cb.get_text() { if !t.is_empty() { return Some(Item::Text(t)); } }
        let i = cb.get_image().ok()?;
        if i.bytes.len() > MAX_RGBA { return None; }
        Some(Item::Image(i.width, i.height, i.bytes.into_owned()))
    }

    /// A message to send if the local clipboard changed since we last looked.
    pub fn outgoing(&mut self, on: &On) -> Option<Msg> {
        if !self.enabled() { return None; }
        let seq = sequence();
        if seq.is_some() && seq == self.seq { return None; } // Windows: nothing new, don't read
        self.seq = seq;
        if is_secret() { return None; }
        let item = self.read()?;
        let h = item.hash();
        if h == self.last { return None; }
        self.last = h;
        let (kind, bytes, label) = match item {
            Item::Text(t) if t.len() <= MAX_TEXT => (ClipKind::Text, t.clone().into_bytes(), t),
            Item::Text(_) => return None,
            Item::Image(w, ht, px) => (ClipKind::Image, to_png(w, ht, &px).filter(|p| p.len() <= MAX_PNG)?, format!("Picture {w}×{ht}")),
        };
        on("clip-out", &label);
        Some(Msg::ClipboardData { kind, bytes })
    }

    /// Apply a clipboard message from the peer. Returns true if it was a clipboard message.
    pub fn incoming(&mut self, m: &Msg, on: &On) -> bool {
        let Msg::ClipboardData { kind, bytes } = m else { return false };
        let Some(cb) = self.cb.as_mut() else { return true };
        let label = match kind {
            ClipKind::Text if bytes.len() <= MAX_TEXT => {
                let Ok(t) = String::from_utf8(bytes.clone()) else { return true };
                if t.is_empty() || Item::Text(t.clone()).hash() == self.last || cb.set_text(t.clone()).is_err() { return true; }
                t
            }
            ClipKind::Image if bytes.len() <= MAX_PNG => {
                let Some((w, h, px)) = from_png(bytes) else { return true };
                if cb.set_image(arboard::ImageData { width: w, height: h, bytes: px.into() }).is_err() { return true; }
                format!("Picture {w}×{h}")
            }
            _ => return true,
        };
        // Remember what the OS actually stored, so it is not echoed back.
        self.last = self.read().map_or(0, |i| i.hash());
        self.seq = sequence();
        on("clip-in", &label);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn png_roundtrip_and_limits() {
        let px: Vec<u8> = (0..4 * 3 * 2).map(|i| i as u8).collect();
        assert_eq!(from_png(&to_png(3, 2, &px).unwrap()), Some((3, 2, px)));
        assert_eq!(from_png(b"not a png"), None);
    }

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
        let png = to_png(2, 2, &[255u8; 16]).unwrap();
        assert!(clip.incoming(&Msg::ClipboardData { kind: ClipKind::Image, bytes: png }, &on));
        assert_eq!(other.get_image().unwrap().width, 2);
        assert!(clip.outgoing(&on).is_none(), "applied picture must not echo back");
        assert!(!clip.incoming(&Msg::Leave, &on));
        assert!(!Clip::new(false).enabled());
        assert_eq!(*log.lock().unwrap(), vec!["clip-out:copied here 123", "clip-in:from peer", "clip-in:Picture 2×2"]);
    }
}
