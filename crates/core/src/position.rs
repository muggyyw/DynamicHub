//! Where the hub sits. All rectangles are physical pixels; sizes are logical.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Device name such as `\\.\DISPLAY1`.
    pub name: String,
    pub bounds: Rect,
    /// Excludes the taskbar and other docked bars.
    pub work: Rect,
    pub dpi: u32,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// The screen edge the hub is attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Dock {
    #[default]
    Top,
    Left,
    Right,
}

impl Dock {
    /// At a side the capsule stands upright.
    pub fn side(self) -> bool {
        self != Self::Top
    }
}

/// Where the user wants the hub on its monitor. Lengths are logical.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub dock: Dock,
    /// Along the top edge.
    pub align: Align,
    pub dx: i32,
    /// Along a side: the hub's middle, as a share of the height.
    pub along: f32,
    /// Distance from the edge.
    pub gap: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MonitorChoice {
    #[default]
    Primary,
    /// Follows the monitor of the foreground window.
    Active,
    Named(String),
}

/// A disconnected or unknown monitor falls back to the primary one.
pub fn choose<'a>(mons: &'a [Monitor], choice: &MonitorChoice, active: Option<&str>) -> Option<&'a Monitor> {
    let by = |n: &str| mons.iter().find(|m| m.name == n);
    match choice {
        MonitorChoice::Named(n) => by(n),
        MonitorChoice::Active => active.and_then(by),
        MonitorChoice::Primary => None,
    }
    .or_else(|| mons.iter().find(|m| m.primary))
    .or(mons.first())
}

pub fn scale(dpi: u32, user: f32) -> f32 {
    dpi as f32 / 96.0 * user.clamp(0.75, 2.0)
}

/// Places a physical size on the monitor and keeps it inside the work area.
pub fn place(m: &Monitor, w: i32, h: i32, s: &Spot) -> Rect {
    let k = m.dpi as f32 / 96.0;
    let (dx, gap) = ((s.dx as f32 * k).round() as i32, (s.gap as f32 * k).round() as i32);
    let wa = m.work;
    let upright = wa.y + (wa.h as f32 * s.along).round() as i32 - h / 2;
    let (x, y) = match (s.dock, s.align) {
        (Dock::Left, _) => (wa.x + gap, upright),
        (Dock::Right, _) => (wa.x + wa.w - w - gap, upright),
        (_, Align::Left) => (wa.x + dx, wa.y + gap),
        (_, Align::Center) => (wa.x + (wa.w - w) / 2 + dx, wa.y + gap),
        (_, Align::Right) => (wa.x + wa.w - w - dx, wa.y + gap),
    };
    Rect { x: x.min(wa.x + wa.w - w).max(wa.x), y: y.min(wa.y + wa.h - h).max(wa.y), w, h }
}

/// The edge a dragged hub belongs to: a side within reach of the pointer, else the top.
/// `reach` is how close, in physical pixels, the pointer has to come to the left and right.
pub fn edge(m: &Monitor, x: i32, reach: (i32, i32)) -> Dock {
    let (l, r) = (x - m.bounds.x, m.bounds.x + m.bounds.w - 1 - x);
    match (l <= reach.0, r <= reach.1) {
        (true, true) => if l <= r { Dock::Left } else { Dock::Right },
        (true, _) => Dock::Left,
        (_, true) => Dock::Right,
        _ => Dock::Top,
    }
}

/// Where a hub comes to rest when it is let go with its middle at `(cx, cy)`.
pub fn drop_at(m: &Monitor, dock: Dock, (cx, cy): (i32, i32), old: &Spot) -> Spot {
    let wa = m.work;
    if dock.side() {
        let along = ((cy - wa.y) as f32 / wa.h.max(1) as f32).clamp(0.0, 1.0);
        return Spot { dock, along, ..*old };
    }
    let dx = ((cx - wa.x - wa.w / 2) as f32 / (m.dpi as f32 / 96.0)).round() as i32;
    // The exact middle is what people mean when they come close to it.
    Spot { dock, align: Align::Center, dx: if dx.abs() <= 16 { 0 } else { dx }, ..*old }
}

/// True when a window covers the whole monitor, taskbar included.
pub fn covers(window: Rect, monitor: Rect) -> bool {
    window.x <= monitor.x
        && window.y <= monitor.y
        && window.x + window.w >= monitor.x + monitor.w
        && window.y + window.h >= monitor.y + monitor.h
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOP: Spot = Spot { dock: Dock::Top, align: Align::Center, dx: 0, along: 0.5, gap: 8 };

    #[test]
    fn sides_hold_the_middle_in_place_while_the_size_changes() {
        for m in &mons() {
            for dock in [Dock::Left, Dock::Right] {
                let s = Spot { dock, along: 0.4, ..TOP };
                let (a, b) = (place(m, 40, 150, &s), place(m, 400, 500, &s));
                assert_eq!(a.y + a.h / 2, b.y + b.h / 2);
                if dock == Dock::Left { assert_eq!(a.x, b.x) } else { assert_eq!(a.x + a.w, b.x + b.w) }
                for along in [0.0, 1.0] {
                    let r = place(m, 400, 500, &Spot { along, ..s });
                    assert!(r.y >= m.work.y && r.y + r.h <= m.work.y + m.work.h);
                }
            }
        }
    }

    #[test]
    fn dragging_picks_the_edge_in_reach() {
        let m = &mons()[1];
        assert_eq!(edge(m, -2560, (90, 60)), Dock::Left);
        assert_eq!(edge(m, -2470, (90, 60)), Dock::Left);
        assert_eq!(edge(m, -2469, (90, 60)), Dock::Top);
        assert_eq!(edge(m, -1, (90, 60)), Dock::Right);
        assert_eq!(edge(m, -62, (90, 60)), Dock::Top);
        assert_eq!(edge(m, -10, (5000, 5000)), Dock::Right, "the nearer one");
    }

    #[test]
    fn a_dropped_hub_stays_where_it_was_let_go() {
        for m in &mons() {
            let cx = m.work.x + m.work.w / 4;
            let s = drop_at(m, Dock::Top, (cx, 700), &TOP);
            let r = place(m, 150, 30, &s);
            assert!((r.x + r.w / 2 - cx).abs() <= 1 && s.gap == TOP.gap);
            let cy = m.work.y + m.work.h / 3;
            let s = drop_at(m, Dock::Right, (0, cy), &TOP);
            let r = place(m, 40, 150, &s);
            assert!((r.y + r.h / 2 - cy).abs() <= 1);
            assert_eq!(drop_at(m, Dock::Top, (m.work.x + m.work.w / 2 + 9, 0), &TOP).dx, 0);
        }
    }

    fn mons() -> Vec<Monitor> {
        vec![
            Monitor {
                name: "A".into(),
                bounds: Rect { x: 0, y: 0, w: 1920, h: 1080 },
                work: Rect { x: 0, y: 0, w: 1920, h: 1032 },
                dpi: 96,
                primary: true,
            },
            Monitor {
                name: "B".into(),
                bounds: Rect { x: -2560, y: -200, w: 2560, h: 1440 },
                work: Rect { x: -2560, y: -140, w: 2560, h: 1380 },
                dpi: 144,
                primary: false,
            },
        ]
    }

    #[test]
    fn selection_falls_back_to_primary() {
        let m = mons();
        assert_eq!(choose(&m, &MonitorChoice::Named("B".into()), None).unwrap().name, "B");
        assert_eq!(choose(&m, &MonitorChoice::Named("gone".into()), None).unwrap().name, "A");
        assert_eq!(choose(&m, &MonitorChoice::Active, Some("B")).unwrap().name, "B");
        assert_eq!(choose(&m, &MonitorChoice::Active, None).unwrap().name, "A");
        assert!(choose(&[], &MonitorChoice::Primary, None).is_none());
    }

    #[test]
    fn centres_on_negative_coordinates_below_a_top_taskbar() {
        let m = &mons()[1];
        let r = place(m, 600, 60, &TOP);
        assert_eq!((r.x, r.y), (-2560 + 980, -140 + 12), "offset scales with DPI");
    }

    #[test]
    fn stays_inside_the_work_area() {
        let m = &mons()[0];
        for a in [Align::Left, Align::Center, Align::Right] {
            for d in [-5000, 5000] {
                let r = place(m, 400, 300, &Spot { align: a, dx: d, gap: d, ..TOP });
                assert!(r.x >= 0 && r.x + 400 <= 1920 && r.y >= 0 && r.y + 300 <= 1032);
            }
        }
    }

    #[test]
    fn scaling_combines_dpi_and_preference() {
        assert_eq!(scale(144, 1.0), 1.5);
        assert_eq!(scale(96, 1.25), 1.25);
        assert_eq!(scale(96, 90.0), 2.0);
    }

    #[test]
    fn maximised_is_not_fullscreen() {
        let m = &mons()[0];
        assert!(covers(m.bounds, m.bounds));
        assert!(!covers(Rect { x: -8, y: -8, w: 1936, h: 1048 }, m.bounds));
    }
}
