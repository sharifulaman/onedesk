//! Edge-crossing state machine (spec §7.2). Pure logic: no I/O, time is passed in, so it is fully testable.
use onedesk_proto::Msg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side { Left, Right, Top, Bottom }
impl Side { fn opposite(self) -> Side { match self { Side::Left => Side::Right, Side::Right => Side::Left, Side::Top => Side::Bottom, Side::Bottom => Side::Top } } }

#[derive(Debug, Clone)]
pub struct Neighbor { pub id: u32, pub side: Side, pub width: f64, pub height: f64 }

/// One monitor of the host, in desktop coordinates (may be negative).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
impl Rect {
    fn contains(&self, px: f64, py: f64) -> bool { px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h }
    fn clamp(&self, px: f64, py: f64) -> (f64, f64) { (px.clamp(self.x, self.x + self.w - 1.0), py.clamp(self.y, self.y + self.h - 1.0)) }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Focus { Local, Remote { id: u32, x: f64, y: f64 } }

/// What the host must do after feeding an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Action { None, Send(u32, Msg), SwitchTo(u32, Msg), ReturnLocal(u32, Msg) }

pub struct Router {
    screens: Vec<Rect>, pub neighbors: Vec<Neighbor>,
    /// Monitor the cursor left from; it comes back there.
    left_from: usize,
    pub delay_ms: u64, pub focus: Focus, pub locked: bool,
    /// Host-screen position (pixels) where the cursor should reappear after `ReturnLocal`.
    pub return_pos: Option<(f64, f64)>,
    edge_since: Option<(Side, u64)>,
}

impl Router {
    pub fn new(host_w: f64, host_h: f64, neighbors: Vec<Neighbor>, delay_ms: u64) -> Self {
        Self { screens: vec![Rect { x: 0.0, y: 0.0, w: host_w, h: host_h }], left_from: 0, neighbors, delay_ms, focus: Focus::Local, locked: false, return_pos: None, edge_since: None }
    }
    pub fn set_screens(&mut self, screens: Vec<Rect>) { if !screens.is_empty() { self.screens = screens; self.left_from = 0; } }

    /// The monitor under (or nearest to) a point, and the outer edges of the desktop the point is touching.
    fn edges(&self, x: f64, y: f64) -> (usize, Vec<Side>) {
        let dist = |r: &Rect| { let (cx, cy) = r.clamp(x, y); (cx - x).abs() + (cy - y).abs() };
        let i = (0..self.screens.len()).min_by(|a, b| dist(&self.screens[*a]).total_cmp(&dist(&self.screens[*b]))).unwrap_or(0);
        let r = self.screens[i];
        let (cx, cy) = r.clamp(x, y);
        // An edge shared with another monitor is not an edge of the desktop.
        let free = |px: f64, py: f64| !self.screens.iter().any(|s| s.contains(px, py));
        let mut out = vec![];
        if x >= r.x + r.w - 1.0 && free(r.x + r.w, cy) { out.push(Side::Right); }
        if x <= r.x && free(r.x - 1.0, cy) { out.push(Side::Left); }
        if y <= r.y && free(cx, r.y - 1.0) { out.push(Side::Top); }
        if y >= r.y + r.h - 1.0 && free(cx, r.y + r.h) { out.push(Side::Bottom); }
        (i, out)
    }
    /// True when a cursor at this point could cross to a device.
    pub fn at_edge(&self, x: f64, y: f64) -> bool { self.edges(x, y).1.into_iter().any(|s| self.nb(s).is_some()) }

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
        let n_side = n.side;
        self.edge_since = None;
        let reach = |r: &Rect| match n_side { Side::Left => -r.x, Side::Right => r.x + r.w, Side::Top => -r.y, Side::Bottom => r.y + r.h };
        self.left_from = (0..self.screens.len()).max_by(|a, b| reach(&self.screens[*a]).total_cmp(&reach(&self.screens[*b]))).unwrap_or(0);
        Some((old, (id, Msg::Enter { x: 0.5, y: 0.5 })))
    }

    fn nb(&self, s: Side) -> Option<&Neighbor> { self.neighbors.iter().find(|n| n.side == s) }

    /// Host cursor moved to absolute (x,y) while focus is Local. `now_ms` is a monotonic clock.
    pub fn local_move(&mut self, x: f64, y: f64, now_ms: u64) -> Action {
        if self.locked || self.focus != Focus::Local { return Action::None; }
        let (screen, edges) = self.edges(x, y);
        let Some(side) = edges.into_iter().find(|s| self.nb(*s).is_some()) else { self.edge_since = None; return Action::None; };
        let since = match self.edge_since { Some((s, t)) if s == side => t, _ => { self.edge_since = Some((side, now_ms)); now_ms } };
        if now_ms - since < self.delay_ms { return Action::None; }
        self.edge_since = None;
        let n = self.nb(side).unwrap().clone();
        let r = self.screens[screen];
        self.left_from = screen;
        let (px, py) = r.clamp(x, y);
        let (fx, fy) = ((px - r.x) / r.w, (py - r.y) / r.h);
        let (nx, ny) = match side { Side::Right => (0.0, fy), Side::Left => (1.0, fy), Side::Bottom => (fx, 0.0), Side::Top => (fx, 1.0) };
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
            let r = self.screens[self.left_from];
            let (hx, hy) = match back { // `back` is the client's edge facing the host
                Side::Left => (r.x + r.w - 2.0, r.y + ny / n.height * r.h),
                Side::Right => (r.x + 1.0, r.y + ny / n.height * r.h),
                Side::Top => (r.x + nx / n.width * r.w, r.y + r.h - 2.0),
                Side::Bottom => (r.x + nx / n.width * r.w, r.y + 1.0),
            };
            self.return_pos = Some(r.clamp(hx, hy));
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
    fn two_monitors_cross_only_at_outer_edges() {
        let mut r = r(0);
        // A second monitor to the right of the primary, sitting lower.
        r.set_screens(vec![Rect { x: 0.0, y: 0.0, w: 2560.0, h: 1440.0 }, Rect { x: 2560.0, y: 360.0, w: 1920.0, h: 1080.0 }]);
        assert_eq!(r.local_move(2559.0, 720.0, 0), Action::None, "the other monitor is there");
        match r.local_move(4479.0, 900.0, 0) { Action::SwitchTo(1, Msg::Enter { x, y }) => { assert_eq!(x, 0.0); assert_eq!(y, 0.5); } a => panic!("{a:?}") }
        r.remote_move(-50, 0);
        let (x, y) = r.return_pos.unwrap(); assert_eq!(x, 4478.0, "back on the monitor it left"); assert!((y - 900.0).abs() < 1.0);
        r.force_local();
        assert!(r.at_edge(2559.0, 10.0), "above the lower monitor the edge is open");
    }
    #[test]
    fn keys_follow_focus() {
        let mut r = r(0); let k = Msg::Ping(1);
        assert_eq!(r.forward(k.clone()), Action::None);
        r.local_move(2559.0, 5.0, 0); assert_eq!(r.forward(k.clone()), Action::Send(1, k));
    }
}
