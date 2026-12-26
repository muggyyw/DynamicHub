//! Widget registry. Each widget is described by data; disabled ones are never started.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetId {
    Quick,
    Media,
    Audio,
    Notifications,
    Timers,
    Clipboard,
    Shelf,
    Transfers,
    Battery,
    System,
    Calendar,
    Launcher,
    Discord,
}

/// How a widget obtains its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    /// The operating system or the user tells it.
    Event,
    /// Sampled, and only while its panel is open.
    WhileVisible,
}

/// What must exist for the widget to be offered at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requires {
    Nothing,
    Battery,
    NotificationConsent,
}

/// Localisation keys are derived: `widget.<key>` for the name (also the accessible
/// name) and `widget.<key>.desc` for the description.
#[derive(Debug)]
pub struct Descriptor {
    pub id: WidgetId,
    pub key: &'static str,
    pub icon: &'static str,
    /// Default activity priority (0-100). Zero means it never posts one.
    pub priority: i32,
    pub update: Update,
    pub requires: Requires,
    pub has_panel: bool,
    pub default_on: bool,
}

#[allow(clippy::too_many_arguments)]
const fn d(
    id: WidgetId, key: &'static str, icon: &'static str, priority: i32,
    update: Update, requires: Requires, has_panel: bool, default_on: bool,
) -> Descriptor {
    Descriptor { id, key, icon, priority, update, requires, has_panel, default_on }
}

pub static WIDGETS: [Descriptor; 13] = [
    d(WidgetId::Quick, "quick", "sliders-horizontal", 0, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Media, "media", "music", 50, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Audio, "audio", "volume-2", 85, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Timers, "timers", "timer", 60, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Shelf, "shelf", "inbox", 20, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Transfers, "transfers", "arrow-down-up", 55, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Calendar, "calendar", "calendar", 0, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::Launcher, "launcher", "layout-grid", 0, Update::Event, Requires::Nothing, true, true),
    d(WidgetId::System, "system", "activity", 0, Update::WhileVisible, Requires::Nothing, true, true),
    d(WidgetId::Battery, "battery", "battery-medium", 80, Update::Event, Requires::Battery, false, true),
    // These read private content, so they start switched off.
    d(WidgetId::Clipboard, "clipboard", "clipboard-list", 0, Update::Event, Requires::Nothing, true, false),
    d(WidgetId::Notifications, "notifications", "bell", 0, Update::Event, Requires::NotificationConsent, true, false),
    d(WidgetId::Discord, "discord", "messages-square", 45, Update::Event, Requires::Nothing, true, false),
];

impl WidgetId {
    pub fn descriptor(self) -> &'static Descriptor {
        WIDGETS.iter().find(|w| w.id == self).expect("every id has a descriptor")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WidgetPref {
    pub id: WidgetId,
    pub enabled: bool,
    pub priority: i32,
    /// Shown as a tab in the hub.
    pub in_hub: bool,
}

pub fn default_prefs() -> Vec<WidgetPref> {
    WIDGETS
        .iter()
        .map(|w| WidgetPref { id: w.id, enabled: w.default_on, priority: w.priority, in_hub: w.has_panel })
        .collect()
}

/// Repairs a stored list: drops duplicates, appends widgets added by newer versions.
pub fn normalize(prefs: &mut Vec<WidgetPref>) {
    let mut seen = Vec::new();
    prefs.retain(|p| {
        let keep = !seen.contains(&p.id);
        seen.push(p.id);
        keep
    });
    for d in default_prefs() {
        if !seen.contains(&d.id) {
            prefs.push(d);
        }
    }
    for p in prefs {
        p.priority = p.priority.clamp(0, 100);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_complete_and_private_widgets_are_opt_in() {
        for p in default_prefs() {
            assert_eq!(p.id.descriptor().id, p.id);
            if matches!(p.id, WidgetId::Clipboard | WidgetId::Notifications | WidgetId::Discord) {
                assert!(!p.enabled);
            }
        }
    }

    #[test]
    fn normalize_repairs_lists() {
        let mut p = default_prefs();
        p.truncate(3);
        p.push(p[0]);
        p[1].priority = 900;
        normalize(&mut p);
        assert_eq!(p.len(), WIDGETS.len());
        assert_eq!(p[1].priority, 100);
    }
}
