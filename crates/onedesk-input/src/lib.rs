//! Input capture (rdev, listen-only: never blocks local input) and injection (enigo).
pub mod keys;
use enigo::{Button as EB, Coordinate, Direction, Keyboard, Mouse, Settings};
use onedesk_proto::{Button, KeyCode, Msg, Modifiers};
use std::collections::HashSet;
pub use rdev;
pub use enigo::Enigo;

pub fn display_size() -> (f64, f64) { rdev::display_size().map(|(w, h)| (w as f64, h as f64)).unwrap_or((1920.0, 1080.0)) }

/// Blocking. Like `capture`, but the callback decides per event: true = swallow (host OS never sees it).
pub fn grab(cb: impl FnMut(&rdev::EventType) -> bool + 'static) -> Result<(), String> {
    let cb = std::cell::RefCell::new(cb);
    // Warping the cursor from inside the callback re-enters the hook on Windows: let those injected events pass.
    rdev::grab(move |ev| match cb.try_borrow_mut() { Ok(mut f) => if f(&ev.event_type) { None } else { Some(ev) }, Err(_) => Some(ev) }).map_err(|e| format!("{e:?}"))
}

/// Teleport the local cursor (absolute pixels).
pub fn warp(en: &mut Enigo, x: f64, y: f64) {
    // enigo's absolute move cannot reach secondary monitors on Windows.
    #[cfg(windows)]
    { let _ = en; unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos(x as i32, y as i32); } }
    #[cfg(not(windows))]
    { let _ = en.move_mouse(x as i32, y as i32, Coordinate::Abs); }
}
/// Release a physical key on this PC.
pub fn release_raw(en: &mut Enigo, raw: u16) { let _ = en.raw(raw, Direction::Release); }
pub fn new_enigo() -> Result<Enigo, String> { Enigo::new(&Settings::default()).map_err(|e| e.to_string()) }

pub fn key_from_rdev(k: rdev::Key) -> Option<KeyCode> { keys::from_rdev(k) }

/// Side buttons arrive from the OS as numbered buttons.
fn button_from_rdev(b: rdev::Button) -> Option<Button> {
    Some(match b {
        rdev::Button::Left => Button::Left, rdev::Button::Right => Button::Right, rdev::Button::Middle => Button::Middle,
        rdev::Button::Unknown(1) if cfg!(target_os = "windows") => Button::Back,
        rdev::Button::Unknown(2) if cfg!(target_os = "windows") => Button::Forward,
        rdev::Button::Unknown(8) if cfg!(target_os = "linux") => Button::Back,
        rdev::Button::Unknown(9) if cfg!(target_os = "linux") => Button::Forward,
        _ => return None,
    })
}

fn enigo_button(b: Button) -> Option<EB> {
    match b {
        Button::Left => Some(EB::Left), Button::Right => Some(EB::Right), Button::Middle => Some(EB::Middle),
        #[cfg(not(target_os = "macos"))] Button::Back => Some(EB::Back),
        #[cfg(not(target_os = "macos"))] Button::Forward => Some(EB::Forward),
        #[cfg(target_os = "macos")] _ => None,
    }
}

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
            let button = button_from_rdev(*b)?;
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
pub struct Injector { en: Enigo, keys: HashSet<u16>, buttons: HashSet<Button>, last_seq: Option<u32>, inside: bool, area: Option<(i32, i32, u32, u32)> }

impl Injector {
    pub fn new() -> Result<Self, String> {
        Ok(Self { en: Enigo::new(&Settings::default()).map_err(|e| e.to_string())?, keys: HashSet::new(), buttons: HashSet::new(), last_seq: None, inside: false, area: None })
    }
    /// Aim absolute moves at one monitor (desktop coordinates) instead of the primary display.
    pub fn set_area(&mut self, x: i32, y: i32, w: u32, h: u32) { self.area = Some((x, y, w, h)); }
    fn move_norm(&mut self, nx: f32, ny: f32) {
        let (x, y, w, h) = self.area.unwrap_or_else(|| { let (w, h) = display_size(); (0, 0, w as u32, h as u32) });
        let (px, py) = (x + (nx.clamp(0.0, 1.0) * w as f32) as i32, y + (ny.clamp(0.0, 1.0) * h as f32) as i32);
        // enigo's absolute move only covers the primary monitor on Windows.
        #[cfg(windows)]
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos(px, py); }
        #[cfg(not(windows))]
        { let _ = self.en.move_mouse(px, py, Coordinate::Abs); }
    }
    pub fn apply(&mut self, m: &Msg) {
        match m {
            Msg::Enter { x, y } => { self.inside = true; self.last_seq = None; self.move_norm(*x, *y); }
            Msg::MouseAbs { x, y, seq } => {
                // Datagrams can be late/reordered: drop stale ones, and any that arrive after Leave.
                if !self.inside || self.last_seq.map_or(false, |l| seq.wrapping_sub(l) as i32 <= 0) { return; }
                self.last_seq = Some(*seq);
                self.move_norm(*x, *y); }
            Msg::Leave => { self.inside = false; self.release_all() }
            Msg::MouseMove { dx, dy } => { let _ = self.en.move_mouse(*dx, *dy, Coordinate::Rel); }
            Msg::MouseButton { button, down } => {
                let Some(b) = enigo_button(*button) else { return };
                if *down { self.buttons.insert(*button); } else { self.buttons.remove(button); }
                let _ = self.en.button(b, if *down { Direction::Press } else { Direction::Release });
            }
            // rdev: positive y = up, positive x = right. enigo: positive = down / right.
            Msg::Scroll { dx, dy } => {
                if *dy as i32 != 0 { let _ = self.en.scroll(-(*dy as i32), enigo::Axis::Vertical); }
                if *dx as i32 != 0 { let _ = self.en.scroll(*dx as i32, enigo::Axis::Horizontal); }
            }
            Msg::Key { code, down, .. } => if let Some(raw) = keys::native(*code) {
                if *down { self.keys.insert(code.0); } else { self.keys.remove(&code.0); }
                let _ = self.en.raw(raw, if *down { Direction::Press } else { Direction::Release });
            },
            _ => {}
        }
    }
    pub fn held(&self) -> (usize, usize) { (self.keys.len(), self.buttons.len()) }
    pub fn release_all(&mut self) {
        for c in self.keys.drain().collect::<Vec<_>>() { if let Some(raw) = keys::native(KeyCode(c)) { let _ = self.en.raw(raw, Direction::Release); } }
        for b in self.buttons.drain().collect::<Vec<_>>() { if let Some(b) = enigo_button(b) { let _ = self.en.button(b, Direction::Release); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hid_mapping() {
        assert_eq!(key_from_rdev(rdev::Key::KeyA), Some(KeyCode(0x04)));
        assert_eq!(key_from_rdev(rdev::Key::Num0), Some(KeyCode(0x27)));
        assert!(keys::native(KeyCode(0x04)).is_some());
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
