//! Input capture (rdev, listen-only: never blocks local input) and injection (enigo).
use enigo::{Button as EB, Coordinate, Direction, Enigo, Key as EK, Keyboard, Mouse, Settings};
use onedesk_proto::{Button, KeyCode, Msg, Modifiers};
use std::collections::HashSet;
pub use rdev;

pub fn display_size() -> (f64, f64) { rdev::display_size().map(|(w, h)| (w as f64, h as f64)).unwrap_or((1920.0, 1080.0)) }

/// Blocking. Like `capture`, but the callback decides per event: true = swallow (host OS never sees it).
pub fn grab(cb: impl FnMut(&rdev::EventType) -> bool + 'static) -> Result<(), String> {
    let cb = std::cell::RefCell::new(cb);
    // Warping the cursor from inside the callback re-enters the hook on Windows: let those injected events pass.
    rdev::grab(move |ev| match cb.try_borrow_mut() { Ok(mut f) => if f(&ev.event_type) { None } else { Some(ev) }, Err(_) => Some(ev) }).map_err(|e| format!("{e:?}"))
}

/// Teleport the local cursor (absolute pixels).
pub fn warp(en: &mut Enigo, x: f64, y: f64) { let _ = en.move_mouse(x as i32, y as i32, Coordinate::Abs); }
pub fn new_enigo() -> Result<Enigo, String> { Enigo::new(&Settings::default()).map_err(|e| e.to_string()) }

/// (rdev key, HID usage, enigo key). Subset for now; unmapped keys are dropped.
fn table() -> Vec<(rdev::Key, u16, EK)> {
    use rdev::Key as R;
    let mut v = vec![];
    let letters = [R::KeyA,R::KeyB,R::KeyC,R::KeyD,R::KeyE,R::KeyF,R::KeyG,R::KeyH,R::KeyI,R::KeyJ,R::KeyK,R::KeyL,R::KeyM,R::KeyN,R::KeyO,R::KeyP,R::KeyQ,R::KeyR,R::KeyS,R::KeyT,R::KeyU,R::KeyV,R::KeyW,R::KeyX,R::KeyY,R::KeyZ];
    for (i, k) in letters.into_iter().enumerate() { v.push((k, 0x04 + i as u16, EK::Unicode((b'a' + i as u8) as char))); }
    let nums = [R::Num1,R::Num2,R::Num3,R::Num4,R::Num5,R::Num6,R::Num7,R::Num8,R::Num9,R::Num0];
    for (i, k) in nums.into_iter().enumerate() { v.push((k, 0x1E + i as u16, EK::Unicode((b'1' + i as u8) as char))); if i == 9 { v.last_mut().unwrap().2 = EK::Unicode('0'); } }
    v.extend([
        (R::Return,0x28,EK::Return),(R::Escape,0x29,EK::Escape),(R::Backspace,0x2A,EK::Backspace),(R::Tab,0x2B,EK::Tab),
        (R::Space,0x2C,EK::Space),(R::LeftArrow,0x50,EK::LeftArrow),(R::RightArrow,0x4F,EK::RightArrow),
        (R::UpArrow,0x52,EK::UpArrow),(R::DownArrow,0x51,EK::DownArrow),(R::ControlLeft,0xE0,EK::Control),
        (R::ShiftLeft,0xE1,EK::Shift),(R::Alt,0xE2,EK::Alt),(R::MetaLeft,0xE3,EK::Meta),
    ]);
    v
}

pub fn key_from_rdev(k: rdev::Key) -> Option<KeyCode> { table().into_iter().find(|t| t.0 == k).map(|t| KeyCode(t.1)) }
fn enigo_key(c: KeyCode) -> Option<EK> { table().into_iter().find(|t| t.1 == c.0).map(|t| t.2) }

/// Translate an rdev event into a protocol message. `last` tracks the cursor to produce relative moves.
pub fn to_msg(e: &rdev::EventType, last: &mut Option<(f64, f64)>) -> Option<Msg> {
    use rdev::EventType as E;
    Some(match e {
        E::MouseMove { x, y } => {
            let m = last.map(|(lx, ly)| Msg::MouseMove { dx: (x - lx) as i32, dy: (y - ly) as i32 });
            *last = Some((*x, *y));
            return m.filter(|m| !matches!(m, Msg::MouseMove { dx: 0, dy: 0 }));
        }
        E::ButtonPress(b) | E::ButtonRelease(b) => {
            let button = match b { rdev::Button::Left => Button::Left, rdev::Button::Right => Button::Right, rdev::Button::Middle => Button::Middle, _ => return None };
            Msg::MouseButton { button, down: matches!(e, E::ButtonPress(_)) }
        }
        E::Wheel { delta_x, delta_y } => Msg::Scroll { dx: *delta_x as f32, dy: *delta_y as f32 },
        E::KeyPress(k) | E::KeyRelease(k) => Msg::Key { code: key_from_rdev(*k)?, down: matches!(e, E::KeyPress(_)), mods: Modifiers(0) },
    })
}

/// Blocking: runs the OS capture loop on the calling thread. Listen-only.
pub fn capture(mut cb: impl FnMut(Msg) + 'static) -> Result<(), String> {
    let mut last = None;
    rdev::listen(move |ev| { if let Some(m) = to_msg(&ev.event_type, &mut last) { cb(m); } }).map_err(|e| format!("{e:?}"))
}

/// Injects messages and remembers what is held so `release_all` can prevent stuck keys (F10).
pub struct Injector { en: Enigo, keys: HashSet<u16>, buttons: HashSet<u8>, last_seq: Option<u32>, inside: bool }

impl Injector {
    pub fn new() -> Result<Self, String> {
        Ok(Self { en: Enigo::new(&Settings::default()).map_err(|e| e.to_string())?, keys: HashSet::new(), buttons: HashSet::new(), last_seq: None, inside: false })
    }
    pub fn apply(&mut self, m: &Msg) {
        match m {
            Msg::Enter { x, y } => { self.inside = true; self.last_seq = None; let (w, h) = display_size(); let _ = self.en.move_mouse((*x as f64 * w) as i32, (*y as f64 * h) as i32, Coordinate::Abs); }
            Msg::MouseAbs { x, y, seq } => {
                // Datagrams can be late/reordered: drop stale ones, and any that arrive after Leave.
                if !self.inside || self.last_seq.map_or(false, |l| seq.wrapping_sub(l) as i32 <= 0) { return; }
                self.last_seq = Some(*seq);
                let (w, h) = display_size(); let _ = self.en.move_mouse((*x as f64 * w) as i32, (*y as f64 * h) as i32, Coordinate::Abs); }
            Msg::Leave => { self.inside = false; self.release_all() }
            Msg::MouseMove { dx, dy } => { let _ = self.en.move_mouse(*dx, *dy, Coordinate::Rel); }
            Msg::MouseButton { button, down } => {
                let (b, id) = match button { Button::Left => (EB::Left, 0), Button::Right => (EB::Right, 1), Button::Middle => (EB::Middle, 2), _ => return };
                if *down { self.buttons.insert(id); } else { self.buttons.remove(&id); }
                let _ = self.en.button(b, if *down { Direction::Press } else { Direction::Release });
            }
            Msg::Scroll { dy, .. } => { let _ = self.en.scroll(-(*dy as i32), enigo::Axis::Vertical); }
            Msg::Key { code, down, .. } => if let Some(k) = enigo_key(*code) {
                if *down { self.keys.insert(code.0); } else { self.keys.remove(&code.0); }
                let _ = self.en.key(k, if *down { Direction::Press } else { Direction::Release });
            },
            _ => {}
        }
    }
    pub fn held(&self) -> (usize, usize) { (self.keys.len(), self.buttons.len()) }
    pub fn release_all(&mut self) {
        for c in self.keys.drain().collect::<Vec<_>>() { if let Some(k) = enigo_key(KeyCode(c)) { let _ = self.en.key(k, Direction::Release); } }
        for b in self.buttons.drain().collect::<Vec<_>>() { let _ = self.en.button([EB::Left, EB::Right, EB::Middle][b as usize], Direction::Release); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hid_mapping() {
        assert_eq!(key_from_rdev(rdev::Key::KeyA), Some(KeyCode(0x04)));
        assert_eq!(key_from_rdev(rdev::Key::Num0), Some(KeyCode(0x27)));
        assert!(enigo_key(KeyCode(0x04)).is_some());
    }
    #[test]
    fn relative_moves() {
        let mut last = None;
        assert!(to_msg(&rdev::EventType::MouseMove { x: 10.0, y: 10.0 }, &mut last).is_none());
        assert_eq!(to_msg(&rdev::EventType::MouseMove { x: 13.0, y: 9.0 }, &mut last), Some(Msg::MouseMove { dx: 3, dy: -1 }));
    }
}

#[cfg(test)]
mod seq_tests {
    /// Same predicate as Injector::apply uses; wrapping-safe "is newer".
    fn newer(last: Option<u32>, seq: u32) -> bool { !last.map_or(false, |l| seq.wrapping_sub(l) as i32 <= 0) }
    #[test] fn ordering() {
        assert!(newer(None, 0)); assert!(newer(Some(5), 6)); assert!(!newer(Some(5), 5)); assert!(!newer(Some(5), 3));
        assert!(newer(Some(u32::MAX), 0)); // wraparound
    }
}
