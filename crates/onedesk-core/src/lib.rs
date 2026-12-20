//! Edge-crossing state machine (spec §7.2). Pure logic: no I/O, time is passed in, so it is fully testable.
use onedesk_proto::Msg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side { Left, Right, Top, Bottom }
impl Side { fn opposite(self) -> Side { match self { Side::Left => Side::Right, Side::Right => Side::Left, Side::Top => Side::Bottom, Side::Bottom => Side::Top } } }

#[derive(Debug, Clone)]
pub struct Neighbor { pub id: u32, pub side: Side, pub width: f64, pub height: f64 }

#[derive(Debug, Clone, PartialEq)]
pub enum Focus { Local, Remote { id: u32, x: f64, y: f64 } }

/// What the host must do after feeding an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Action { None, Send(u32, Msg), SwitchTo(u32, Msg), ReturnLocal(u32, Msg) }

pub struct Router {
    pub host_w: f64, pub host_h: f64, pub neighbors: Vec<Neighbor>,
    pub delay_ms: u64, pub focus: Focus, pub locked: bool,
    /// Host-screen position (pixels) where the cursor should reappear after `ReturnLocal`.
    pub return_pos: Option<(f64, f64)>,
    edge_since: Option<(Side, u64)>,
}

impl Router {
    pub fn new(host_w: f64, host_h: f64, neighbors: Vec<Neighbor>, delay_ms: u64) -> Self {
        Self { host_w, host_h, neighbors, delay_ms, focus: Focus::Local, locked: false, return_pos: None, edge_since: None }
    }
    /// Add a device on its side. Refused if that edge is already taken.
    pub fn add(&mut self, n: Neighbor) -> bool {
        if self.nb(n.side).is_some() { return false; }
        self.neighbors.push(n); true
    }
    /// Forget a device. If it had the cursor, control comes home.
    pub fn remove(&mut self, id: u32) {
        if matches!(self.focus, Focus::Remote { id: f, .. } if f == id) { self.force_local(); }
        self.neighbors.retain(|n| n.id != id);
    }
    /// Hotkey jump to the middle of a device's screen. Returns (message for the old device, message for the new one).
    pub fn jump(&mut self, id: u32) -> Option<(Option<(u32, Msg)>, (u32, Msg))> {
        let n = self.neighbors.iter().find(|n| n.id == id)?;
        let old = match self.focus { Focus::Remote { id: f, .. } if f == id => return None, Focus::Remote { id: f, .. } => Some((f, Msg::Leave)), Focus::Local => None };
        self.focus = Focus::Remote { id, x: n.width / 2.0, y: n.height / 2.0 };
        self.edge_since = None;
        Some((old, (id, Msg::Enter { x: 0.5, y: 0.5 })))
    }

    fn nb(&self, s: Side) -> Option<&Neighbor> { self.neighbors.iter().find(|n| n.side == s) }

    /// Host cursor moved to absolute (x,y) while focus is Local. `now_ms` is a monotonic clock.
    pub fn local_move(&mut self, x: f64, y: f64, now_ms: u64) -> Action {
        if self.locked || self.focus != Focus::Local { return Action::None; }
        let side = if x >= self.host_w - 1.0 { Some(Side::Right) } else if x <= 0.0 { Some(Side::Left) }
            else if y <= 0.0 { Some(Side::Top) } else if y >= self.host_h - 1.0 { Some(Side::Bottom) } else { None };
        let Some(side) = side.filter(|s| self.nb(*s).is_some()) else { self.edge_since = None; return Action::None; };
        let since = match self.edge_since { Some((s, t)) if s == side => t, _ => { self.edge_since = Some((side, now_ms)); now_ms } };
        if now_ms - since < self.delay_ms { return Action::None; }
        self.edge_since = None;
        let n = self.nb(side).unwrap().clone();
        let (nx, ny) = match side {
            Side::Right => (0.0, y / self.host_h), Side::Left => (1.0, y / self.host_h),
            Side::Bottom => (x / self.host_w, 0.0), Side::Top => (x / self.host_w, 1.0),
        };
        self.focus = Focus::Remote { id: n.id, x: nx * n.width, y: ny * n.height };
        Action::SwitchTo(n.id, Msg::Enter { x: nx as f32, y: ny as f32 })
    }

    /// Raw relative motion while focus is Remote: tracks the virtual cursor and decides when to return.
    pub fn remote_move(&mut self, dx: i32, dy: i32) -> Action {
        let Focus::Remote { id, x, y } = self.focus else { return Action::None };
        let n = self.neighbors.iter().find(|n| n.id == id).unwrap().clone();
        let (nx, ny) = (x + dx as f64, y + dy as f64);
        // Leaving through the edge that faces the host.
        let back = n.side.opposite();
        let exits = match back { Side::Left => nx < 0.0, Side::Right => nx > n.width, Side::Top => ny < 0.0, Side::Bottom => ny > n.height };
        if exits && !self.locked {
            self.focus = Focus::Local;
            let (hx, hy) = match back { // `back` is the client's edge facing the host
                Side::Left => (self.host_w - 2.0, ny / n.height * self.host_h),
                Side::Right => (1.0, ny / n.height * self.host_h),
                Side::Top => (nx / n.width * self.host_w, self.host_h - 2.0),
                Side::Bottom => (nx / n.width * self.host_w, 1.0),
            };
            self.return_pos = Some((hx.clamp(0.0, self.host_w - 1.0), hy.clamp(0.0, self.host_h - 1.0)));
            return Action::ReturnLocal(id, Msg::Leave);
        }
        self.focus = Focus::Remote { id, x: nx.clamp(0.0, n.width), y: ny.clamp(0.0, n.height) };
        Action::Send(id, Msg::MouseMove { dx, dy })
    }

    /// Keys, buttons and scroll go to whoever has focus.
    /// Virtual cursor on the remote screen, normalised 0..1. Loss-tolerant to send (absolute, not a delta).
    pub fn remote_norm(&self, seq: u32) -> Option<Msg> {
        let Focus::Remote { id, x, y } = self.focus else { return None };
        let n = self.neighbors.iter().find(|n| n.id == id)?;
        Some(Msg::MouseAbs { x: (x / n.width) as f32, y: (y / n.height) as f32, seq })
    }

    /// Emergency exit (hotkey): always hands control back to the host.
    pub fn force_local(&mut self) { self.focus = Focus::Local; self.edge_since = None; }

    pub fn forward(&self, m: Msg) -> Action { match self.focus { Focus::Remote { id, .. } => Action::Send(id, m), Focus::Local => Action::None } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(delay: u64) -> Router { Router::new(2560.0, 1440.0, vec![Neighbor { id: 1, side: Side::Right, width: 1470.0, height: 956.0 }], delay) }

    #[test]
    fn crosses_right_with_normalised_y() {
        let mut r = r(0);
        match r.local_move(2559.0, 720.0, 0) { Action::SwitchTo(1, Msg::Enter { x, y }) => { assert_eq!(x, 0.0); assert_eq!(y, 0.5); } a => panic!("{a:?}") }
        assert_eq!(r.focus, Focus::Remote { id: 1, x: 0.0, y: 478.0 });
    }
    #[test]
    fn no_neighbor_no_cross() { let mut r = r(0); assert_eq!(r.local_move(0.0, 100.0, 0), Action::None); assert_eq!(r.focus, Focus::Local); }
    #[test]
    fn switch_delay_enforced_and_reset() {
        let mut r = r(150);
        assert_eq!(r.local_move(2559.0, 10.0, 0), Action::None);
        assert_eq!(r.local_move(2559.0, 10.0, 100), Action::None);
        assert_eq!(r.local_move(100.0, 10.0, 120), Action::None); // left the edge: timer resets
        assert_eq!(r.local_move(2559.0, 10.0, 130), Action::None);
        assert!(matches!(r.local_move(2559.0, 10.0, 290), Action::SwitchTo(..)));
    }
    #[test]
    fn returns_when_leaving_back_edge() {
        let mut r = r(0); r.local_move(2559.0, 720.0, 0);
        assert!(matches!(r.remote_move(50, 0), Action::Send(1, Msg::MouseMove { .. })));
        assert_eq!(r.remote_move(-60, 0), Action::ReturnLocal(1, Msg::Leave));
        assert_eq!(r.focus, Focus::Local);
        let (x, y) = r.return_pos.unwrap(); assert_eq!(x, 2558.0); assert!((y - 720.0).abs() < 1.0);
    }
    #[test]
    fn lock_blocks_crossing_both_ways() {
        let mut a = r(0); a.locked = true; assert_eq!(a.local_move(2559.0, 5.0, 0), Action::None);
        let mut b = r(0); b.local_move(2559.0, 5.0, 0); b.locked = true;
        assert!(matches!(b.remote_move(-500, 0), Action::Send(..))); assert!(matches!(b.focus, Focus::Remote { .. }));
    }
    #[test]
    fn remote_norm_tracks_virtual_cursor() {
        let mut r = r(0); assert_eq!(r.remote_norm(0), None);
        r.local_move(2559.0, 720.0, 0); r.remote_move(735, 0);
        assert_eq!(r.remote_norm(7), Some(Msg::MouseAbs { x: 0.5, y: 0.5, seq: 7 }));
    }
    #[test]
    fn several_devices_add_jump_remove() {
        let mut r = r(0);
        assert!(!r.add(Neighbor { id: 2, side: Side::Right, width: 800.0, height: 600.0 }), "edge already taken");
        assert!(r.add(Neighbor { id: 2, side: Side::Left, width: 800.0, height: 600.0 }));
        assert!(matches!(r.local_move(0.0, 10.0, 0), Action::SwitchTo(2, _)));
        let (old, new) = r.jump(1).unwrap();
        assert_eq!(old, Some((2, Msg::Leave))); assert_eq!(new, (1, Msg::Enter { x: 0.5, y: 0.5 }));
        assert!(r.jump(1).is_none(), "already there");
        r.remove(1); assert_eq!(r.focus, Focus::Local); assert!(r.jump(1).is_none());
    }
    #[test]
    fn keys_follow_focus() {
        let mut r = r(0); let k = Msg::Ping(1);
        assert_eq!(r.forward(k.clone()), Action::None);
        r.local_move(2559.0, 5.0, 0); assert_eq!(r.forward(k.clone()), Action::Send(1, k));
    }
}
