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
pub fn place(m: &Monitor, w: i32, h: i32, align: Align, dx: i32, dy: i32) -> Rect {
    let k = m.dpi as f32 / 96.0;
    let (dx, dy) = ((dx as f32 * k).round() as i32, (dy as f32 * k).round() as i32);
    let wa = m.work;
    let x = match align {
        Align::Left => wa.x + dx,
        Align::Center => wa.x + (wa.w - w) / 2 + dx,
        Align::Right => wa.x + wa.w - w - dx,
    };
    Rect {
        x: x.min(wa.x + wa.w - w).max(wa.x),
        y: (wa.y + dy).min(wa.y + wa.h - h).max(wa.y),
        w,
        h,
    }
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
        let r = place(m, 600, 60, Align::Center, 0, 8);
        assert_eq!((r.x, r.y), (-2560 + 980, -140 + 12), "offset scales with DPI");
    }

    #[test]
    fn stays_inside_the_work_area() {
        let m = &mons()[0];
        for a in [Align::Left, Align::Center, Align::Right] {
            for d in [-5000, 5000] {
                let r = place(m, 400, 300, a, d, d);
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
