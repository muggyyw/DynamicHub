//! The floating interface's state machine. Inputs are independent facts; the visible
//! state is derived from them, so contradictory states cannot be represented.
use crate::widgets::WidgetId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubState {
    Idle,
    DoNotDisturb,
    Compact,
    Multiple,
    Expanded,
    Panel(WidgetId),
    Notification,
    DragDrop,
    Hidden,
    Suppressed,
}

impl HubState {
    pub fn visible(self) -> bool {
        !matches!(self, Self::Hidden | Self::Suppressed)
    }
    /// How prominent the state is; growing means expansion timing.
    pub fn weight(self) -> u8 {
        match self {
            Self::Hidden | Self::Suppressed => 0,
            Self::Idle | Self::DoNotDisturb => 1,
            Self::Compact | Self::Multiple => 2,
            Self::Notification | Self::DragDrop => 3,
            Self::Expanded => 4,
            Self::Panel(_) => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HubMachine {
    /// Turned off by the user (settings, tray or hotkey).
    pub hidden: bool,
    /// A fullscreen app, game or presentation owns the monitor.
    pub fullscreen: bool,
    /// Notifications may appear over it all the same.
    pub over: bool,
    pub dnd: bool,
    pub dragging: bool,
    pub notification: bool,
    pub activities: usize,
    /// The capsule keeps the summary of the last tab, even while activities run.
    pub glance: bool,
    expanded: bool,
    panel: Option<WidgetId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Expand,
    OpenPanel(WidgetId),
    /// Escape or outside click: closes one level.
    Back,
    CloseAll,
}

impl HubMachine {
    pub fn input(&mut self, i: Input) {
        match i {
            Input::Expand if self.panel.is_none() && self.activities > 0 && !self.glance => self.expanded = true,
            Input::Expand => {}
            Input::OpenPanel(w) => {
                self.panel = Some(w);
                self.expanded = false;
            }
            Input::Back => {
                if self.panel.take().is_none() {
                    self.expanded = false;
                }
            }
            Input::CloseAll => {
                self.panel = None;
                self.expanded = false;
            }
        }
    }

    /// Nothing is left to show large: the next activity starts small again.
    pub fn settle(&mut self) {
        self.expanded &= self.activities > 0 && !self.glance;
    }

    pub fn panel(&self) -> Option<WidgetId> {
        self.panel
    }

    pub fn state(&self) -> HubState {
        if self.hidden {
            HubState::Hidden
        } else if self.dragging {
            HubState::DragDrop
        } else if let Some(w) = self.panel {
            // Opened on purpose (hotkey), so it wins over fullscreen suppression.
            HubState::Panel(w)
        } else if self.fullscreen && !(self.over && self.notification) {
            HubState::Suppressed
        } else if self.notification {
            HubState::Notification
        } else if self.expanded && self.activities > 0 {
            HubState::Expanded
        } else {
            match if self.glance { 0 } else { self.activities } {
                0 if self.dnd => HubState::DoNotDisturb,
                0 => HubState::Idle,
                1 => HubState::Compact,
                _ => HubState::Multiple,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_tab_stays_while_activities_run() {
        let mut m = HubMachine { activities: 2, glance: true, ..Default::default() };
        assert_eq!(m.state(), HubState::Idle);
        m.input(Input::Expand);
        assert_eq!(m.state(), HubState::Idle);
        m.notification = true;
        assert_eq!(m.state(), HubState::Notification, "notifications still come through");
    }

    #[test]
    fn walks_through_every_state() {
        let mut m = HubMachine::default();
        assert_eq!(m.state(), HubState::Idle);
        m.dnd = true;
        assert_eq!(m.state(), HubState::DoNotDisturb);
        m.activities = 1;
        assert_eq!(m.state(), HubState::Compact);
        m.activities = 2;
        assert_eq!(m.state(), HubState::Multiple);
        m.input(Input::Expand);
        assert_eq!(m.state(), HubState::Expanded);
        m.notification = true;
        assert_eq!(m.state(), HubState::Notification);
        m.notification = false;
        assert_eq!(m.state(), HubState::Expanded, "a notification is only an interlude");
        m.input(Input::OpenPanel(WidgetId::Audio));
        assert_eq!(m.state(), HubState::Panel(WidgetId::Audio));
        m.dragging = true;
        assert_eq!(m.state(), HubState::DragDrop);
        m.hidden = true;
        assert_eq!(m.state(), HubState::Hidden);
    }

    #[test]
    fn a_later_activity_starts_small() {
        let mut m = HubMachine { activities: 1, ..Default::default() };
        m.input(Input::Expand);
        m.settle();
        assert_eq!(m.state(), HubState::Expanded);
        m.activities = 0;
        m.settle();
        m.activities = 1;
        assert_eq!(m.state(), HubState::Compact);
    }

    #[test]
    fn notifications_can_appear_over_a_game() {
        let mut m = HubMachine { fullscreen: true, over: true, activities: 1, ..Default::default() };
        assert_eq!(m.state(), HubState::Suppressed, "nothing else does");
        m.notification = true;
        assert_eq!(m.state(), HubState::Notification);
        m.hidden = true;
        assert_eq!(m.state(), HubState::Hidden);
    }

    #[test]
    fn fullscreen_suppresses_everything_but_a_deliberate_panel() {
        let mut m = HubMachine { fullscreen: true, activities: 3, notification: true, ..Default::default() };
        assert_eq!(m.state(), HubState::Suppressed);
        m.input(Input::OpenPanel(WidgetId::Quick));
        assert!(m.state().visible());
        m.input(Input::Back);
        assert_eq!(m.state(), HubState::Suppressed);
    }

    #[test]
    fn expansion_needs_an_activity_and_collapses_when_it_ends() {
        let mut m = HubMachine::default();
        m.input(Input::Expand);
        assert_eq!(m.state(), HubState::Idle);
        m.activities = 1;
        m.input(Input::Expand);
        m.activities = 0;
        assert_eq!(m.state(), HubState::Idle);
    }
}
