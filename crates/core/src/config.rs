//! User settings: schema, limits, migration.
use crate::{hotkey::Hotkey, sound::Sound, position::{Align, Dock, MonitorChoice, Spot}, store::{self, Loaded},
    theme::{Appearance, Color}, widgets::{self, WidgetId, WidgetPref}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const SCHEMA: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    System,
    En,
    Tr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IdleContent {
    /// The live summary of the tab that was open last.
    #[default]
    LastTab,
    Time,
    DateTime,
    Icon,
}

/// The shape of the hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    #[default]
    Classic,
    /// Grows out of the screen edge it is attached to.
    Notch,
    NotchCover,
    /// Every activity in a bubble of its own beside the capsule.
    Bubbles,
    /// Takes its colours from the artwork of what is playing.
    Cover,
}

impl Look {
    pub const ALL: [Self; 5] = [Self::Classic, Self::Notch, Self::NotchCover, Self::Bubbles, Self::Cover];
    pub fn notch(self) -> bool {
        matches!(self, Self::Notch | Self::NotchCover)
    }
    pub fn cover(self) -> bool {
        matches!(self, Self::Cover | Self::NotchCover)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClickAction {
    /// Expand the current activity first; a second click opens the panel.
    #[default]
    Expand,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fullscreen {
    Hide,
    /// Hidden, but notifications still appear for a moment.
    #[default]
    Notify,
    /// Stay visible over fullscreen windows.
    Show,
}

/// When the mouse goes through the hub to the program below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Through {
    /// While a game or a fullscreen program is in front.
    #[default]
    Games,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeFormat {
    #[default]
    System,
    H24,
    H12,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub name: String,
    /// File, folder, program, `shell:` item or `ms-settings:`/`http(s):` address.
    pub target: String,
    pub args: String,
    /// Shows a live activity until the started program ends.
    pub track: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema: u32,
    pub onboarded: bool,
    // General
    pub enabled: bool,
    pub start_hidden: bool,
    pub language: Language,
    pub time_format: TimeFormat,
    pub tray_icon: bool,
    // Appearance
    pub appearance: Appearance,
    pub look: Look,
    pub accent: String,
    pub media_accent: bool,
    pub opacity: f32,
    pub scale: f32,
    pub idle_width: f32,
    pub radius: f32,
    pub shadow: f32,
    pub speed: f32,
    pub reduced_motion: bool,
    pub idle: IdleContent,
    pub last_tab: Option<WidgetId>,
    /// Ask the Microsoft Store for a new version once a day (copies from there only).
    pub update_check: bool,
    /// Do not offer it again before this time (Unix, milliseconds).
    pub update_after: u64,
    /// When the Store last said that this is the newest version.
    pub update_looked: u64,
    // Position
    pub monitor: MonitorChoice,
    pub dock: Dock,
    /// Middle of the hub along a side, as a share of the height.
    pub along: f32,
    pub align: Align,
    pub offset_x: i32,
    pub offset_y: i32,
    pub fullscreen: Fullscreen,
    pub through: Through,
    // Activities
    pub widgets: Vec<WidgetPref>,
    pub expire_secs: u32,
    pub auto_expand: bool,
    pub dnd: bool,
    pub notify_secs: u32,
    pub notify_blocked: Vec<String>,
    pub notify_priority: Vec<String>,
    pub low_battery: u8,
    /// Sounds for finished timers and reminders.
    pub sounds: bool,
    pub sound: Sound,
    pub sound_volume: f32,
    /// Hold Windows' own banners back while the hub shows notifications.
    pub only_hub: bool,
    pub visualizer: bool,
    // Interaction
    pub click: ClickAction,
    pub hover_expand: bool,
    pub hover_delay: u32,
    pub outside_click: bool,
    pub hotkey_hub: String,
    pub hotkey_clipboard: String,
    pub hotkey_hide: String,
    // Privacy
    pub hide_sensitive: bool,
    pub clip_limit: u32,
    pub clip_days: u32,
    pub clip_images: bool,
    pub clip_excluded: Vec<String>,
    pub private_mode: bool,
    pub shelf_persist: bool,
    pub logging: bool,
    // Advanced
    pub refresh_ms: u32,
    // Content
    pub shortcuts: Vec<Shortcut>,
    pub favorites: Vec<String>,
    pub focus_minutes: u32,
    pub break_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            onboarded: false,
            enabled: true,
            start_hidden: false,
            language: Language::System,
            time_format: TimeFormat::System,
            tray_icon: true,
            appearance: Appearance::Dark,
            look: Look::Classic,
            accent: "#8DA8F8".into(),
            media_accent: true,
            opacity: 1.0,
            scale: 1.0,
            idle_width: 150.0,
            radius: 24.0,
            shadow: 0.6,
            speed: 1.0,
            reduced_motion: false,
            idle: IdleContent::LastTab,
            last_tab: None,
            update_check: true,
            update_after: 0,
            update_looked: 0,
            monitor: MonitorChoice::Primary,
            dock: Dock::Top,
            along: 0.5,
            align: Align::Center,
            offset_x: 0,
            offset_y: 8,
            fullscreen: Fullscreen::Notify,
            through: Through::Games,
            widgets: widgets::default_prefs(),
            expire_secs: 4,
            auto_expand: false,
            dnd: false,
            notify_secs: 5,
            notify_blocked: vec![],
            notify_priority: vec![],
            low_battery: 20,
            sounds: true,
            sound: Sound::Bling,
            sound_volume: 0.5,
            only_hub: true,
            visualizer: true,
            click: ClickAction::Expand,
            hover_expand: false,
            hover_delay: 350,
            outside_click: true,
            hotkey_hub: "Ctrl+Alt+Space".into(),
            hotkey_clipboard: "Ctrl+Alt+V".into(),
            hotkey_hide: "Ctrl+Alt+H".into(),
            hide_sensitive: false,
            clip_limit: 100,
            clip_days: 7,
            clip_images: true,
            clip_excluded: vec![],
            private_mode: false,
            shelf_persist: false,
            logging: true,
            refresh_ms: 1500,
            shortcuts: vec![],
            favorites: vec![],
            focus_minutes: 25,
            break_minutes: 5,
        }
    }
}

impl Settings {
    /// Accepts any older schema and any out-of-range value; rejects non-settings JSON.
    pub fn from_json(bytes: &[u8]) -> Option<Self> {
        let mut v: Value = serde_json::from_slice(bytes).ok()?;
        migrate(&mut v)?;
        let defaults = serde_json::to_value(Self::default()).ok()?;
        let obj = v.as_object_mut()?;
        // A widget that no longer exists must not cost the user the order of the others.
        if let Some(w) = obj.get_mut("widgets").and_then(Value::as_array_mut) {
            w.retain(|w| serde_json::from_value::<WidgetPref>(w.clone()).is_ok());
        }
        // One invalid field must not cost the user every other setting.
        for (k, d) in defaults.as_object()? {
            let Some(cur) = obj.get(k) else { continue };
            let mut probe = serde_json::Map::new();
            probe.insert(k.clone(), cur.clone());
            if serde_json::from_value::<Self>(Value::Object(probe)).is_err() {
                obj.insert(k.clone(), d.clone());
            }
        }
        let mut s: Self = serde_json::from_value(v).ok()?;
        s.sanitize();
        Some(s)
    }

    pub fn load(path: &Path) -> (Self, Loaded) {
        store::load_with(path, Self::from_json)
    }

    pub fn spot(&self) -> Spot {
        Spot { dock: self.dock, align: self.align, dx: self.offset_x, along: self.along, gap: self.offset_y }
    }
    pub fn set_spot(&mut self, s: Spot) {
        (self.dock, self.align, self.offset_x, self.along, self.offset_y) = (s.dock, s.align, s.dx, s.along, s.gap);
    }

    pub fn sanitize(&mut self) {
        let d = Self::default();
        self.schema = SCHEMA;
        if Color::parse(&self.accent).is_none() {
            self.accent = d.accent;
        }
        let clampf = |v: &mut f32, lo: f32, hi: f32, def: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { def };
        clampf(&mut self.opacity, 0.6, 1.0, 1.0);
        clampf(&mut self.scale, 0.75, 2.0, 1.0);
        clampf(&mut self.idle_width, 90.0, 260.0, 150.0);
        clampf(&mut self.radius, 8.0, 32.0, 24.0);
        clampf(&mut self.shadow, 0.0, 1.0, 0.6);
        clampf(&mut self.sound_volume, 0.0, 1.0, 0.5);
        clampf(&mut self.speed, 0.5, 2.0, 1.0);
        clampf(&mut self.along, 0.0, 1.0, 0.5);
        self.offset_x = self.offset_x.clamp(-4000, 4000);
        self.offset_y = self.offset_y.clamp(0, 400);
        self.expire_secs = self.expire_secs.clamp(2, 30);
        self.notify_secs = self.notify_secs.clamp(2, 30);
        self.low_battery = self.low_battery.clamp(5, 50);
        self.hover_delay = self.hover_delay.clamp(100, 2000);
        self.clip_limit = self.clip_limit.clamp(10, 500);
        self.clip_days = self.clip_days.clamp(1, 90);
        self.refresh_ms = self.refresh_ms.clamp(500, 10_000);
        self.focus_minutes = self.focus_minutes.clamp(1, 180);
        self.break_minutes = self.break_minutes.clamp(1, 60);
        self.shortcuts.truncate(50);
        self.favorites.truncate(100);
        for (h, def) in [
            (&mut self.hotkey_hub, d.hotkey_hub),
            (&mut self.hotkey_clipboard, d.hotkey_clipboard),
            (&mut self.hotkey_hide, d.hotkey_hide),
        ] {
            if !h.is_empty() && Hotkey::parse(h).is_none() {
                *h = def;
            }
        }
        widgets::normalize(&mut self.widgets);
    }

    pub fn widget(&self, id: WidgetId) -> &WidgetPref {
        self.widgets.iter().find(|w| w.id == id).expect("normalised list holds every widget")
    }
    pub fn widget_mut(&mut self, id: WidgetId) -> &mut WidgetPref {
        self.widgets.iter_mut().find(|w| w.id == id).expect("normalised list holds every widget")
    }
    pub fn on(&self, id: WidgetId) -> bool {
        self.widget(id).enabled
    }
}

fn migrate(v: &mut Value) -> Option<()> {
    let o = v.as_object_mut()?;
    let from = o.get("schema").and_then(Value::as_u64)?;
    if from < 2 {
        // Schema 1 stored a single theme name and percentages.
        if let Some(t) = o.remove("theme") {
            o.insert("appearance".into(), t);
        }
        for k in ["opacity", "scale", "shadow"] {
            if let Some(p) = o.get(k).and_then(Value::as_f64).filter(|p| *p > 2.0) {
                o.insert(k.into(), (p / 100.0).into());
            }
        }
    }
    // Schema 3 introduced the last tab as the default; a deliberate other choice stays.
    if from < 3 && o.get("idle").is_some_and(|i| i == "time") {
        o.remove("idle");
    }
    // Schema 4 lets notifications through over games; hiding everything was the default before.
    if from < 4 && o.get("fullscreen").is_some_and(|f| f == "hide") {
        o.remove("fullscreen");
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut s = Settings { monitor: MonitorChoice::Named(r"\\.\DISPLAY2".into()), ..Default::default() };
        s.shortcuts.push(Shortcut { name: "Çalışma".into(), target: r"C:\İş".into(), args: String::new(), track: true });
        let b = serde_json::to_vec(&s).unwrap();
        assert_eq!(Settings::from_json(&b), Some(s));
    }

    #[test]
    fn migrates_schema_one() {
        let s = Settings::from_json(br#"{"schema":1,"theme":"light","scale":125,"opacity":90}"#).unwrap();
        assert_eq!(s.schema, SCHEMA);
        assert_eq!(s.appearance, Appearance::Light);
        assert_eq!((s.scale, s.opacity), (1.25, 0.9));
    }

    #[test]
    fn migrates_the_idle_default() {
        let idle = |j: &str| Settings::from_json(j.as_bytes()).unwrap().idle;
        assert_eq!(idle(r#"{"schema":2,"idle":"time"}"#), IdleContent::LastTab);
        assert_eq!(idle(r#"{"schema":2,"idle":"icon"}"#), IdleContent::Icon);
        assert_eq!(idle(r#"{"schema":3,"idle":"time"}"#), IdleContent::Time);
    }

    #[test]
    fn a_removed_widget_leaves_the_others_alone() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let w = v["widgets"].as_array_mut().unwrap();
        w.reverse();
        w[0]["enabled"] = true.into();
        let first = w[0]["id"].clone();
        w.insert(1, serde_json::json!({ "id": "discord", "enabled": true, "priority": 45, "in_hub": true }));
        v["discord_app"] = "123456789012345678".into();
        let s = Settings::from_json(v.to_string().as_bytes()).unwrap();
        assert_eq!(serde_json::to_value(s.widgets[0].id).unwrap(), first);
        assert!(s.widgets[0].enabled && s.widgets.len() == widgets::WIDGETS.len());
    }

    #[test]
    fn migrates_the_fullscreen_default() {
        let f = |j: &str| Settings::from_json(j.as_bytes()).unwrap().fullscreen;
        assert_eq!(f(r#"{"schema":3,"fullscreen":"hide"}"#), Fullscreen::Notify);
        assert_eq!(f(r#"{"schema":3,"fullscreen":"show"}"#), Fullscreen::Show);
        assert_eq!(f(r#"{"schema":4,"fullscreen":"hide"}"#), Fullscreen::Hide);
    }

    #[test]
    fn bad_fields_fall_back_individually() {
        let s = Settings::from_json(br##"{"schema":2,"scale":"big","accent":"red","clip_limit":99999,
            "hotkey_hub":"A","notify_secs":9,"future_field":1}"##).unwrap();
        let d = Settings::default();
        assert_eq!((s.scale, &s.accent, s.clip_limit), (1.0, &d.accent, 500));
        assert_eq!((s.hotkey_hub, s.notify_secs), (d.hotkey_hub, 9));
    }

    #[test]
    fn rejects_foreign_files() {
        for b in [&b"[]"[..], b"{}", b"hello", br#"{"name":"x"}"#] {
            assert!(Settings::from_json(b).is_none());
        }
    }

    #[test]
    fn corrupted_settings_recover() {
        let d = store::temp_dir("config");
        let p = d.join("settings.json");
        let mut s = Settings::default();
        store::save(&p, &s).unwrap();
        s.scale = 1.5;
        store::save(&p, &s).unwrap();
        std::fs::write(&p, "{\"schema\":2,").unwrap();
        assert_eq!(Settings::load(&p), (Settings::default(), Loaded::Recovered));
        std::fs::remove_dir_all(d).unwrap();
    }
}
