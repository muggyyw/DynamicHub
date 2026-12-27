//! A small immediate-mode interface toolkit. A frame draws the controls and records
//! one `Node` per control; input, keyboard focus and UI Automation all work on those
//! nodes, so nothing visible can be missing from the accessibility tree.
use crate::gfx::*;
use hub_core::{anim::{Motion, Spring}, i18n::Lang, theme::{Color, Theme}};
use std::collections::HashMap;

pub type Id = u32;

/// Stable identifier from a name and an index.
pub fn id(name: &str, n: usize) -> Id {
    let h = name.bytes().chain(n.to_le_bytes()).fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
    // UI Automation runtime ids are signed; keep them positive.
    h & 0x7fff_ffff | 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle,
    Slider,
    Edit,
    Tab,
    Text,
    Progress,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: Id,
    pub rect: R,
    pub role: Role,
    pub name: String,
    pub value: String,
    pub checked: bool,
    pub enabled: bool,
    pub range: Option<(f32, f32, f32)>,
    /// The name is not visible, so a tooltip shows it.
    pub tip: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Back,
    Delete,
    Enter,
    WordBack,
}

#[derive(Default)]
struct Scroll {
    pos: Option<Spring>,
    max: f32,
    view: R,
    /// Frame that last drew it.
    drawn: u32,
}

#[derive(Default)]
struct Edit {
    caret: usize,
    all: bool,
    x: f32,
}

#[derive(Default)]
pub struct UiState {
    pub nodes: Vec<Node>,
    pub mouse: Option<(f32, f32)>,
    hover: Option<Id>,
    hover_since: u64,
    pub pressed: Option<Id>,
    pub press_at: (f32, f32),
    pub focus: Option<Id>,
    pub focus_ring: bool,
    focus_moved: bool,
    clicked: Option<Id>,
    set: Option<(Id, f32)>,
    /// A press that moved far enough to become a drag.
    pub dragged: Option<Id>,
    keys: Vec<Key>,
    pub paste: Option<String>,
    anims: HashMap<(Id, u8), (Spring, u32)>,
    scrolls: HashMap<Id, Scroll>,
    edit: Edit,
    frame: u32,
    pub animating: bool,
}

impl UiState {
    fn at(&self, x: f32, y: f32) -> Option<&Node> {
        self.nodes.iter().rev().find(|n| n.role != Role::Text && n.role != Role::Progress && n.rect.has(x, y))
    }
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn mouse_move(&mut self, x: f32, y: f32, now: u64) -> bool {
        self.mouse = Some((x, y));
        let h = self.at(x, y).filter(|n| n.enabled).map(|n| n.id);
        let mut dirty = h != self.hover;
        if dirty {
            self.hover = h;
            self.hover_since = now;
        }
        if let Some(p) = self.pressed {
            dirty |= self.slide(p, x);
            if self.dragged.is_none() && (x - self.press_at.0).hypot(y - self.press_at.1) > 5.0 {
                self.dragged = Some(p);
            }
        }
        dirty
    }
    fn slide(&mut self, id: Id, x: f32) -> bool {
        let Some(n) = self.node(id).filter(|n| n.role == Role::Slider) else { return false };
        let Some((lo, hi, _)) = n.range else { return false };
        let t = ((x - n.rect.x - 8.0) / (n.rect.w - 16.0).max(1.0)).clamp(0.0, 1.0);
        self.set = Some((id, lo + (hi - lo) * t));
        true
    }
    pub fn mouse_leave(&mut self) {
        self.mouse = None;
        self.hover = None;
    }
    /// Returns whether a control took the press.
    pub fn mouse_down(&mut self, x: f32, y: f32) -> bool {
        self.focus_ring = false;
        self.press_at = (x, y);
        let n = self.at(x, y).filter(|n| n.enabled).map(|n| (n.id, n.role));
        self.pressed = n.map(|n| n.0);
        self.focus = self.pressed;
        if let Some((id, Role::Slider)) = n {
            self.slide(id, x);
        }
        if let Some((_, Role::Edit)) = n {
            self.edit = Edit { caret: usize::MAX, ..Default::default() };
        }
        n.is_some()
    }
    pub fn mouse_up(&mut self, x: f32, y: f32) {
        let p = self.pressed.take();
        let was_drag = self.dragged.take().is_some();
        if let Some(n) = p.and_then(|p| self.node(p)) {
            if n.rect.has(x, y) && !(was_drag && n.role == Role::Slider) {
                self.clicked = p;
            }
        }
    }
    pub fn cancel_press(&mut self) {
        self.pressed = None;
        self.dragged = None;
    }
    pub fn wheel(&mut self, x: f32, y: f32, notches: f32, ms: f32) -> bool {
        // Only what the last frame drew: areas of other pages keep their position, not the wheel.
        let live = |s: &Scroll| s.max > 0.0 && s.drawn == self.frame;
        let under = self.scrolls.iter().find(|(_, s)| live(s) && s.view.has(x, y)).map(|(k, _)| *k);
        // In a list that scrolls, passing over a slider must not change it.
        if under.is_none() {
            if let Some((id, lo, hi, v)) = self.at(x, y).and_then(|n| n.range.filter(|_| n.role == Role::Slider).map(|r| (n.id, r.0, r.1, r.2))) {
                self.set = Some((id, (v + notches * (hi - lo) * 0.04).clamp(lo, hi)));
                return true;
            }
        }
        // Beside it, as over the tabs that were just clicked, the wheel moves the only list there is.
        let mut all = self.scrolls.iter().filter(|(_, s)| live(s)).map(|(k, _)| *k);
        let only = all.next().filter(|_| all.next().is_none());
        let Some(s) = under.or(only).and_then(|k| self.scrolls.get_mut(&k)) else { return false };
        let p = s.pos.get_or_insert(Spring::new(0.0));
        p.to((p.target() - notches * 56.0).clamp(0.0, s.max), ms);
        true
    }
    pub fn move_focus(&mut self, back: bool) {
        let v: Vec<Id> = self.nodes.iter().filter(|n| n.enabled && n.role != Role::Text && n.role != Role::Progress).map(|n| n.id).collect();
        if v.is_empty() {
            return;
        }
        let i = self.focus.and_then(|f| v.iter().position(|&x| x == f));
        let n = v.len();
        let next = match (i, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.set_focus(v[next]);
        self.focus_ring = true;
    }
    pub fn set_focus(&mut self, id: Id) {
        self.focus = Some(id);
        self.focus_moved = true;
        self.edit = Edit { caret: usize::MAX, all: true, x: 0.0 };
    }
    pub fn focused_role(&self) -> Option<Role> {
        self.focus.and_then(|f| self.node(f)).map(|n| n.role)
    }
    pub fn click(&mut self, id: Id) {
        self.clicked = Some(id);
    }
    pub fn peek_click(&self) -> Option<Id> {
        self.clicked
    }
    pub fn set_value(&mut self, id: Id, v: f32) {
        self.set = Some((id, v));
    }
    pub fn select_all(&mut self) {
        self.edit.all = true;
    }
    pub fn key(&mut self, k: Key) {
        self.focus_ring = true;
        match (self.focused_role(), k) {
            (Some(Role::Edit), _) => self.keys.push(k),
            (Some(Role::Slider), Key::Left | Key::Down | Key::Right | Key::Up | Key::Home | Key::End) => {
                let n = self.focus.and_then(|f| self.node(f)).and_then(|n| n.range.map(|r| (n.id, r)));
                if let Some((id, (lo, hi, v))) = n {
                    let st = (hi - lo) * 0.05;
                    let v = match k {
                        Key::Left | Key::Down => v - st,
                        Key::Right | Key::Up => v + st,
                        Key::Home => lo,
                        _ => hi,
                    };
                    self.set = Some((id, v.clamp(lo, hi)));
                }
            }
            (Some(_), Key::Enter | Key::Char(' ')) => self.clicked = self.focus,
            (_, Key::Down | Key::Right) => self.move_focus(false),
            (_, Key::Up | Key::Left) => self.move_focus(true),
            _ => {}
        }
    }
    /// Work that this frame produced and the next one must show.
    pub fn pending(&self) -> bool {
        self.clicked.is_some() || self.set.is_some() || !self.keys.is_empty()
    }
    pub fn tooltip_due(&self, now: u64) -> Option<(&Node, u64)> {
        let n = self.hover.and_then(|h| self.node(h))?;
        (self.pressed.is_none() && n.tip).then(|| (n, (self.hover_since + 600).saturating_sub(now)))
    }
    /// Forget positions and focus when different content takes over.
    pub fn reset_view(&mut self) {
        self.scrolls.clear();
        self.focus = None;
        self.keys.clear();
    }
}

pub struct Ui<'a> {
    pub p: Painter<'a>,
    pub st: &'a mut UiState,
    pub th: Theme,
    pub lang: Lang,
    pub motion: Motion,
    pub dt: f32,
    /// Outgoing content is painted but takes no part in input or accessibility.
    pub inert: bool,
    pub clip: R,
    /// Outline of the whole hub, where it is more than a rounded rectangle.
    pub shape: Option<windows::Win32::Graphics::Direct2D::ID2D1Geometry>,
    scroll: Option<Id>,
    clicked: Option<Id>,
    set: Option<(Id, f32)>,
}

impl<'a> Ui<'a> {
    pub fn begin(p: Painter<'a>, st: &'a mut UiState, th: Theme, lang: Lang, motion: Motion, dt: f32, view: R) -> Self {
        st.nodes.clear();
        st.animating = false;
        st.frame += 1;
        let (clicked, set) = (st.clicked.take(), st.set.take());
        Self { p, st, th, lang, motion, dt, inert: false, clip: view, shape: None, scroll: None, clicked, set }
    }

    /// Returns whether another frame is needed.
    pub fn end(self) -> bool {
        let f = self.st.frame;
        self.st.anims.retain(|_, (_, seen)| *seen == f);
        self.st.focus_moved = false;
        self.st.keys.clear();
        self.st.paste = None;
        // A click may have changed something drawn earlier in this same frame.
        self.st.animating || self.clicked.is_some() || self.set.is_some()
    }

    pub fn t(&self, k: &str) -> &'static str {
        hub_core::i18n::tr(self.lang, k)
    }

    /// Animated value tied to a control.
    pub fn anim(&mut self, id: Id, slot: u8, target: f32, ms: f32) -> f32 {
        let f = self.st.frame;
        let (s, seen) = self.st.anims.entry((id, slot)).or_insert((Spring::new(target), f));
        *seen = f;
        if s.target() != target {
            s.to(target, ms);
        }
        s.step(self.dt);
        self.st.animating |= s.active();
        s.value
    }

    /// From 0 to 1, starting when something is first drawn.
    pub fn appear(&mut self, id: Id, ms: f32) -> f32 {
        let f = self.st.frame;
        self.st.anims.entry((id, 9)).or_insert((Spring::new(0.0), f));
        self.anim(id, 9, 1.0, ms)
    }

    fn screen(&self, q: R) -> R {
        let (dx, dy) = self.p.offset();
        r(q.x + dx, q.y + dy, q.w, q.h)
    }

    #[allow(clippy::too_many_arguments)]
    fn node(&mut self, id: Id, q: R, role: Role, name: &str, value: &str, checked: bool, enabled: bool, range: Option<(f32, f32, f32)>) {
        if self.inert {
            return;
        }
        let s = self.screen(q);
        if self.st.focus == Some(id) && self.st.focus_moved {
            if let Some(sc) = self.scroll.and_then(|k| self.st.scrolls.get_mut(&k)) {
                let p = sc.pos.get_or_insert(Spring::new(0.0));
                let over = (s.bottom() + 8.0 - sc.view.bottom()).max(0.0) - (sc.view.y + 8.0 - s.y).max(0.0);
                if over != 0.0 {
                    p.to((p.target() + over).clamp(0.0, sc.max.max(over)), self.motion.content());
                    self.st.animating = true;
                }
            }
        }
        self.st.nodes.push(Node {
            id,
            rect: s.clip(&self.clip),
            role,
            name: name.into(),
            value: value.into(),
            checked,
            enabled,
            range,
            tip: false,
        });
    }
    /// Gives the control added last a tooltip.
    pub fn tip(&mut self) {
        if let Some(n) = self.st.nodes.last_mut().filter(|_| !self.inert) {
            n.tip = true;
        }
    }

    fn state(&mut self, id: Id, enabled: bool) -> (f32, f32) {
        let hot = enabled && !self.inert && self.st.hover == Some(id);
        let down = hot && self.st.pressed == Some(id);
        let ms = self.motion.hover();
        (self.anim(id, 0, hot as u8 as f32, ms), self.anim(id, 1, down as u8 as f32, ms))
    }

    fn took(&self, id: Id, enabled: bool) -> bool {
        enabled && !self.inert && self.clicked == Some(id)
    }

    fn ring(&self, id: Id, q: R, radius: f32) {
        if self.st.focus == Some(id) && self.st.focus_ring && !self.inert {
            self.p.stroke(q.inset(-2.0), radius + 2.0, 2.0, self.th.accent);
        }
    }

    // ----- static content -----

    pub fn text(&mut self, q: R, s: &str, f: Font, c: Color, a: Al) {
        self.p.text(q, s, f, c, a);
        if !s.is_empty() {
            let i = id(s, (q.y * 7.0 + q.x) as i32 as usize);
            self.node(i, q, Role::Text, s, "", false, true, None);
        }
    }
    pub fn label(&mut self, q: R, s: &str) {
        self.text(q, s, Font::Body, self.th.text, Al::Left);
    }
    pub fn caption(&mut self, q: R, s: &str) {
        self.text(q, s, Font::Caption, self.th.text2, Al::Left);
    }
    pub fn para(&mut self, q: R, s: &str, f: Font, c: Color) -> f32 {
        let h = self.p.g.measure_wrapped(s, f, q.w).1.min(q.h);
        self.p.para(q, s, f, c, Al::Left);
        self.node(id(s, q.y as i32 as usize), r(q.x, q.y, q.w, h), Role::Text, s, "", false, true, None);
        h
    }
    pub fn bar(&mut self, i: Id, q: R, t: f32, c: Color, name: &str) {
        let v = self.anim(i, 2, t.clamp(0.0, 1.0), self.motion.content());
        self.p.fill(q, q.h / 2.0, self.th.text.alpha(0.12));
        self.p.fill(r(q.x, q.y, (q.w * v).max(if t > 0.0 { q.h } else { 0.0 }), q.h), q.h / 2.0, c);
        self.node(i, q, Role::Progress, name, &format!("{:.0}%", t * 100.0), false, true, Some((0.0, 100.0, t * 100.0)));
    }
    /// The same standing up, filling from the bottom.
    pub fn bar_up(&mut self, i: Id, q: R, t: f32, c: Color, name: &str) {
        let v = self.anim(i, 2, t.clamp(0.0, 1.0), self.motion.content());
        let h = (q.h * v).max(if t > 0.0 { q.w } else { 0.0 });
        self.p.fill(q, q.w / 2.0, self.th.text.alpha(0.12));
        self.p.fill(r(q.x, q.bottom() - h, q.w, h), q.w / 2.0, c);
        self.node(i, q, Role::Progress, name, &format!("{:.0}%", t * 100.0), false, true, Some((0.0, 100.0, t * 100.0)));
    }
    /// Explains an empty list in place.
    pub fn empty(&mut self, q: R, icon: &'static str, title: &str, hint: &str) {
        let w = q.w - 48.0;
        let th = self.p.g.measure_wrapped(hint, Font::Caption, w).1;
        let y = q.y + (q.h - 28.0 - 24.0 - th).max(0.0) / 2.0;
        self.p.icon(r(q.x, y, q.w, 22.0), icon, 22.0, self.th.muted);
        self.text(r(q.x, y + 28.0, q.w, 20.0), title, Font::BodyStrong, self.th.text2, Al::Center);
        let tw = self.p.g.measure_wrapped(hint, Font::Caption, w).0.min(w);
        let b = r(q.cx() - tw / 2.0, y + 50.0, tw + 1.0, 60.0);
        self.p.para(b, hint, Font::Caption, self.th.muted, Al::Center);
        self.node(id("hint", 0), b, Role::Text, hint, "", false, true, None);
    }

    // ----- controls -----

    /// Invisible hit area with hover and press feedback behind custom content.
    pub fn hit(&mut self, i: Id, q: R, name: &str, radius: f32) -> bool {
        self.hit_role(i, q, name, radius, Role::Button, false)
    }
    /// The whole capsule as one control: its highlight follows the capsule while that
    /// changes size, instead of showing a second shape inside it.
    pub fn hit_all(&mut self, i: Id, q: R, name: &str, radius: f32) -> bool {
        let (h, d) = self.state(i, true);
        let c = self.clip;
        let rad = radius.min(c.h / 2.0).min(c.w / 2.0);
        match &self.shape {
            Some(g) => self.p.fill_shape(g, self.th.hover.fade(h + d * 0.8)),
            None => self.p.fill(c, rad, self.th.hover.fade(h + d * 0.8)),
        }
        self.ring(i, c, rad);
        self.node(i, q, Role::Button, name, "", false, true, None);
        self.took(i, true)
    }
    pub fn hit_role(&mut self, i: Id, q: R, name: &str, radius: f32, role: Role, checked: bool) -> bool {
        let (h, d) = self.state(i, true);
        self.p.fill(q, radius, self.th.hover.fade(h + d * 0.8));
        self.ring(i, q, radius);
        self.node(i, q, role, name, "", checked, true, None);
        self.took(i, true)
    }

    pub fn icon_button(&mut self, i: Id, q: R, icon: &'static str, name: &str) -> bool {
        self.icon_button_with(i, q, icon, name, 16.0, self.th.text, true)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn icon_button_with(&mut self, i: Id, q: R, icon: &'static str, name: &str, size: f32, c: Color, enabled: bool) -> bool {
        let (h, d) = self.state(i, enabled);
        let rad = (q.h / 2.0).min(10.0);
        self.p.fill(q, rad, self.th.hover.fade(h + d));
        self.ring(i, q, rad);
        let c = if enabled { c } else { self.th.muted.fade(0.55) };
        self.p.icon(q, icon, size * (1.0 - 0.08 * d), c);
        self.node(i, q, Role::Button, name, "", false, enabled, None);
        self.tip();
        self.took(i, enabled)
    }
    /// Icon that is filled while active, such as mute.
    pub fn icon_toggle(&mut self, i: Id, q: R, icon: &'static str, name: &str, on: bool, enabled: bool) -> bool {
        let (h, d) = self.state(i, enabled);
        let a = self.anim(i, 2, on as u8 as f32, self.motion.content());
        let rad = (q.h / 2.0).min(12.0);
        self.p.fill(q, rad, self.th.surface2.mix(self.th.accent, a));
        self.p.fill(q, rad, self.th.hover.fade(h + d));
        self.outline(q, rad);
        self.ring(i, q, rad);
        let c = if enabled { self.th.text.mix(self.th.on_accent, a) } else { self.th.muted.fade(0.55) };
        self.p.icon(q, icon, 16.0 * (1.0 - 0.08 * d), c);
        self.node(i, q, Role::Toggle, name, "", on, enabled, None);
        self.tip();
        self.took(i, enabled)
    }
    fn outline(&self, q: R, rad: f32) {
        if self.th.high_contrast {
            self.p.stroke(q, rad, 1.0, self.th.border);
        }
    }

    pub fn button(&mut self, i: Id, q: R, label: &str, primary: bool) -> bool {
        self.button_with(i, q, None, label, primary, true)
    }
    pub fn button_with(&mut self, i: Id, q: R, icon: Option<&'static str>, label: &str, primary: bool, enabled: bool) -> bool {
        let (h, d) = self.state(i, enabled);
        let rad = 8.0;
        let (bg, mut fg) = if primary { (self.th.accent, self.th.on_accent) } else { (self.th.elevated, self.th.text) };
        self.p.fill(q, rad, if enabled { bg } else { bg.fade(0.45) });
        self.p.fill(q, rad, if primary { self.th.on_accent.alpha(0.10).fade(h + d) } else { self.th.hover.fade(h + d) });
        if !primary {
            self.p.stroke(q, rad, 1.0, self.th.border);
        }
        self.ring(i, q, rad);
        if !enabled {
            fg = fg.fade(0.5);
        }
        let mut t = q.inset(0.0);
        if let Some(ic) = icon {
            let tw = self.p.g.measure(label, Font::Body).min(q.w - 32.0);
            let x = q.cx() - (tw + 20.0) / 2.0;
            self.p.icon(r(x, q.y, 14.0, q.h), ic, 14.0, fg);
            t = r(x + 20.0, q.y, q.right() - x - 22.0, q.h);
            self.p.text(t, label, Font::Body, fg, Al::Left);
        } else {
            t = t.inset(0.0);
            self.p.text(r(t.x + 6.0, t.y, t.w - 12.0, t.h), label, Font::Body, fg, Al::Center);
        }
        self.node(i, q, Role::Button, label, "", false, enabled, None);
        self.took(i, enabled)
    }
    pub fn button_width(&self, label: &str, icon: bool) -> f32 {
        (self.p.g.measure(label, Font::Body) + if icon { 44.0 } else { 26.0 }).max(64.0).ceil()
    }

    pub fn toggle(&mut self, i: Id, q: R, name: &str, v: &mut bool) -> bool {
        let q = r(q.right() - 40.0, q.cy() - 11.0, 40.0, 22.0);
        let (h, _) = self.state(i, true);
        let t = self.anim(i, 2, *v as u8 as f32, self.motion.content());
        self.p.fill(q, 11.0, self.th.elevated.mix(self.th.accent, t));
        self.p.stroke(q, 11.0, 1.0, if self.th.high_contrast { self.th.text } else { self.th.muted.fade(0.6 * (1.0 - t)) });
        let k = 14.0 + h;
        self.p.fill(r(q.x + 4.0 + 18.0 * t - h / 2.0, q.cy() - k / 2.0, k, k), k / 2.0, self.th.text2.mix(self.th.on_accent, t));
        self.ring(i, q, 11.0);
        self.node(i, q, Role::Toggle, name, "", *v, true, None);
        let hit = self.took(i, true);
        if hit {
            *v = !*v;
        }
        hit
    }

    /// Returns the new value while the user is changing it.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(&mut self, i: Id, q: R, v: f32, lo: f32, hi: f32, name: &str, value: &str, c: Color) -> Option<f32> {
        let set = self.set.filter(|s| s.0 == i && !self.inert).map(|s| s.1);
        let v = set.unwrap_or(v);
        let (h, _) = self.state(i, true);
        let active = self.anim(i, 1, (self.st.pressed == Some(i)) as u8 as f32, self.motion.hover());
        let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let track = r(q.x + 8.0, q.cy() - 2.0, q.w - 16.0, 4.0);
        self.p.fill(track, 2.0, self.th.text.alpha(0.16));
        self.p.fill(r(track.x, track.y, track.w * t, 4.0), 2.0, c);
        let k = 12.0 + 2.0 * h + active;
        self.p.fill(r(track.x + track.w * t - k / 2.0, q.cy() - k / 2.0, k, k), k / 2.0, self.th.text);
        self.ring(i, r(q.x, q.cy() - 10.0, q.w, 20.0), 10.0);
        self.node(i, r(q.x, q.cy() - 14.0, q.w, 28.0), Role::Slider, name, value, false, true, Some((lo, hi, v)));
        set
    }

    /// One of several mutually exclusive choices. Returns the picked index.
    pub fn segmented(&mut self, i: Id, q: R, items: &[&str], cur: usize) -> Option<usize> {
        self.p.fill(q, 8.0, self.th.surface2);
        self.p.stroke(q, 8.0, 1.0, self.th.border);
        let w = q.w / items.len() as f32;
        let x = self.anim(i, 3, cur as f32, self.motion.content());
        self.p.fill(r(q.x + x * w, q.y, w, q.h).inset(3.0), 6.0, if self.th.high_contrast { self.th.accent } else { self.th.elevated.mix(self.th.text, 0.10) });
        let mut out = None;
        for (n, s) in items.iter().enumerate() {
            let c = r(q.x + n as f32 * w, q.y, w, q.h);
            let on = n == cur;
            if self.hit_role(id("seg", i as usize * 16 + n), c.inset(3.0), s, 6.0, Role::Tab, on) && !on {
                out = Some(n);
            }
            let fg = if on && self.th.high_contrast { self.th.on_accent } else if on { self.th.text } else { self.th.text2 };
            self.p.text(c.inset(4.0), s, Font::Body, fg, Al::Center);
        }
        out
    }

    /// Single-line text field. Returns `true` when Enter was pressed.
    pub fn edit(&mut self, i: Id, q: R, s: &mut String, hint: &str, max: usize) -> bool {
        let focused = self.st.focus == Some(i) && !self.inert;
        let (h, _) = self.state(i, true);
        self.p.fill(q, 8.0, self.th.surface2);
        self.p.stroke(q, 8.0, 1.0, if focused { self.th.accent } else { self.th.border.fade(1.0 + h) });
        let mut enter = false;
        let mut chars: Vec<char> = s.chars().collect();
        if focused {
            let e = &mut self.st.edit;
            e.caret = e.caret.min(chars.len());
            let mut insert: Vec<Key> = std::mem::take(&mut self.st.keys);
            if let Some(p) = self.st.paste.take() {
                insert.extend(p.chars().filter(|c| !c.is_control()).map(Key::Char));
            }
            for k in insert {
                let edits = matches!(k, Key::Char(_) | Key::Back | Key::Delete | Key::WordBack);
                if e.all && edits {
                    chars.clear();
                    e.caret = 0;
                    e.all = false;
                    if !matches!(k, Key::Char(_)) {
                        continue;
                    }
                }
                e.all = false;
                match k {
                    Key::Char(c) if chars.len() < max => {
                        chars.insert(e.caret, c);
                        e.caret += 1;
                    }
                    Key::Back if e.caret > 0 => {
                        e.caret -= 1;
                        chars.remove(e.caret);
                    }
                    Key::WordBack => {
                        while e.caret > 0 && chars[e.caret - 1] == ' ' {
                            e.caret -= 1;
                            chars.remove(e.caret);
                        }
                        while e.caret > 0 && chars[e.caret - 1] != ' ' {
                            e.caret -= 1;
                            chars.remove(e.caret);
                        }
                    }
                    Key::Delete if e.caret < chars.len() => {
                        chars.remove(e.caret);
                    }
                    Key::Left => e.caret = e.caret.saturating_sub(1),
                    Key::Right => e.caret = (e.caret + 1).min(chars.len()),
                    Key::Home => e.caret = 0,
                    Key::End => e.caret = chars.len(),
                    Key::Enter => enter = true,
                    _ => {}
                }
            }
            *s = chars.iter().collect();
        }
        let t = r(q.x + 10.0, q.y, q.w - 20.0, q.h);
        if s.is_empty() {
            self.p.text(t, hint, Font::Body, self.th.muted, Al::Left);
        }
        self.p.push_clip(t.inset(-1.0));
        if focused {
            let before: String = chars[..self.st.edit.caret.min(chars.len())].iter().collect();
            let cx = self.p.g.measure(&before, Font::Body);
            let e = &mut self.st.edit;
            e.x = e.x.clamp((cx - t.w + 2.0).max(0.0), cx.max(0.0));
            let (ox, all) = (e.x, e.all);
            let full = self.p.g.measure(s, Font::Body);
            if all && !s.is_empty() {
                self.p.fill(r(t.x - ox, q.cy() - 9.0, full, 18.0), 3.0, self.th.accent.alpha(0.35));
            }
            self.p.text(r(t.x - ox, t.y, full + 4.0, t.h), s, Font::Body, self.th.text, Al::Left);
            self.p.fill(r(t.x - ox + cx, q.cy() - 8.0, 1.5, 16.0), 0.0, self.th.accent);
        } else {
            self.p.text(t, s, Font::Body, self.th.text, Al::Left);
        }
        self.p.pop_clip();
        self.node(i, q, Role::Edit, hint, &s.clone(), false, true, None);
        enter
    }

    /// Scrollable column. `f` receives the content origin and returns the content height.
    pub fn scroll(&mut self, i: Id, q: R, f: impl FnOnce(&mut Self, R) -> f32) {
        let dt = self.dt;
        let sc = self.st.scrolls.entry(i).or_default();
        sc.view = q;
        if !self.inert {
            sc.drawn = self.st.frame;
        }
        let max = sc.max;
        let p = sc.pos.get_or_insert(Spring::new(0.0));
        if p.target() > max {
            p.to(max, 0.0);
        }
        p.step(dt);
        let (y, moving) = (p.value, p.active());
        self.st.animating |= moving;
        let (dx, dy) = self.p.offset();
        let old = (self.clip, self.scroll);
        self.clip = self.clip.clip(&self.screen(q));
        self.scroll = Some(i);
        self.p.push_clip(q);
        self.p.set_offset(dx, dy - y);
        let h = f(self, q);
        self.p.set_offset(dx, dy);
        self.p.pop_clip();
        (self.clip, self.scroll) = old;
        let sc = self.st.scrolls.get_mut(&i).expect("inserted above");
        sc.max = (h - q.h).max(0.0);
        if sc.max > 0.0 {
            let len = (q.h * q.h / h).max(24.0);
            let ty = q.y + (q.h - len) * (y / sc.max).clamp(0.0, 1.0);
            self.p.fill(r(q.right() - 3.0, ty, 3.0, len), 1.5, self.th.text.alpha(0.22));
        }
    }

    /// Whether a row is worth drawing; keeps long lists cheap.
    pub fn visible(&self, q: R) -> bool {
        // Focus must be able to reach rows just outside the view.
        !self.screen(q).inset(-60.0).clip(&self.clip).empty()
    }

    pub fn tooltip(&mut self, view: R, now: u64) -> Option<u64> {
        let (q, name, wait) = {
            let (n, wait) = self.st.tooltip_due(now)?;
            (n.rect, n.name.clone(), wait)
        };
        if wait > 0 {
            return Some(wait);
        }
        let w = (self.p.g.measure(&name, Font::Caption) + 16.0).min(view.w - 8.0);
        let below = q.bottom() + 28.0 < view.bottom();
        let b = r(
            (q.cx() - w / 2.0).clamp(view.x + 4.0, view.right() - w - 4.0),
            if below { q.bottom() + 5.0 } else { q.y - 27.0 },
            w,
            22.0,
        );
        self.p.fill(b, 6.0, self.th.elevated.alpha(1.0));
        self.p.stroke(b, 6.0, 1.0, if self.th.high_contrast { self.th.text } else { self.th.text.alpha(0.14) });
        self.p.text(b, &name, Font::Caption, self.th.text, Al::Center);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(drawn: u32, x: f32) -> Scroll {
        Scroll { pos: None, max: 300.0, view: r(x, 0.0, 100.0, 100.0), drawn }
    }
    fn at(u: &UiState, k: &str) -> f32 {
        u.scrolls[&id(k, 0)].pos.as_ref().map_or(0.0, |p| p.target())
    }

    #[test]
    fn the_wheel_moves_the_page_on_screen_and_nothing_else() {
        // Several other pages: the order inside the map must not matter.
        let mut u = UiState { frame: 9, ..Default::default() };
        for (i, k) in ["a", "b", "c", "d", "e", "f", "g"].into_iter().enumerate() {
            u.scrolls.insert(id(k, 0), area(i as u32, 100.0));
        }
        u.scrolls.insert(id("now", 0), area(9, 100.0));
        assert!(u.wheel(150.0, 50.0, -1.0, 0.0));
        assert_eq!(at(&u, "now"), 56.0);
        // Beside it, over the tabs.
        assert!(u.wheel(20.0, 50.0, -1.0, 0.0));
        assert_eq!(at(&u, "now"), 112.0);
        assert!(["a", "b", "c", "d", "e", "f", "g"].iter().all(|k| at(&u, k) == 0.0));
    }

    #[test]
    fn a_slider_takes_the_wheel_only_where_nothing_scrolls() {
        let slider = || Node { id: id("s", 0), rect: r(100.0, 0.0, 100.0, 20.0), role: Role::Slider, range: Some((0.0, 100.0, 50.0)), enabled: true, name: String::new(), value: String::new(), checked: false, tip: false };
        let mut u = UiState { frame: 1, nodes: vec![slider()], ..Default::default() };
        assert!(u.wheel(150.0, 10.0, 1.0, 0.0));
        assert_eq!(u.set, Some((id("s", 0), 54.0)));
        let mut u = UiState { frame: 1, nodes: vec![slider()], ..Default::default() };
        u.scrolls.insert(id("now", 0), area(1, 100.0));
        assert!(u.wheel(150.0, 10.0, -1.0, 0.0));
        assert!(u.set.is_none() && at(&u, "now") == 56.0);
    }
}
