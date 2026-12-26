//! Everything the interface shows, and the commands it can issue. Integrations only
//! ever talk to this through `Event`s, which keeps them independent of each other.
use crate::gfx::Img;
use hub_core::{
    activity::ActivityManager, clipboard::History, config::Settings, datetime::Date, discord::{Clip, Person, Voice}, mixer::{self, Owner}, i18n::Lang, machine::HubMachine, position::Dock,
    reminders::Reminders, shelf::Shelf, theme::Theme, timers::Timers,
    transfer::{Collision, Job, Outcome, Plan, Progress, Rate}, widgets::WidgetId,
};
use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::{atomic::AtomicBool, Arc}};

#[derive(Clone, Debug, Default)]
pub struct Session {
    /// Application id as Windows reports it.
    pub id: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Img>,
    pub playing: bool,
    pub can_play: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_seek: bool,
    /// Seconds, sampled at `at` (unix milliseconds).
    pub pos: f64,
    pub len: f64,
    pub at: u64,
    pub rate: f64,
}

impl Session {
    pub fn position(&self, now: u64) -> f64 {
        let run = if self.playing { now.saturating_sub(self.at) as f64 / 1000.0 * self.rate } else { 0.0 };
        (self.pos + run).clamp(0.0, self.len.max(0.0))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Media {
    pub sessions: Vec<Session>,
    pub current: usize,
}
impl Media {
    pub fn now(&self) -> Option<&Session> {
        self.sessions.get(self.current)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Endpoint {
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppVolume {
    pub key: String,
    pub name: String,
    pub owner: Owner,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audio {
    pub output: Option<Endpoint>,
    pub input: Option<Endpoint>,
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub apps: Vec<AppVolume>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    pub level: f32,
    pub plugged: bool,
    pub charging: bool,
    pub saver: bool,
    pub secs_left: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu: Option<f32>,
    pub down: f64,
    pub up: f64,
    pub disk: Option<f64>,
    pub uptime: u64,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u32,
    pub app: String,
    /// The identity Windows files its settings under.
    pub app_id: String,
    pub icon: Option<Img>,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    Unknown,
    Allowed,
    Denied,
    /// This Windows installation does not offer the API to the app.
    Unavailable,
}

#[derive(Clone, Debug, Default)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
}

/// Where things stand with Discord.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link {
    /// Switched off or not set up.
    #[default]
    Off,
    /// Discord is not running.
    Absent,
    /// Permission is missing; the key of a text says why, if there is a reason.
    Ready(&'static str),
    /// Discord is asking the user.
    Asking,
    On(Voice),
}

/// Something the hub itself announces for a moment.
#[derive(Clone, Debug)]
pub struct Notice {
    pub icon: &'static str,
    pub image: Option<Img>,
    pub source: String,
    pub title: String,
    pub body: String,
    pub open: Option<WidgetId>,
    pub important: bool,
    /// Windows notification to remove when dismissed.
    pub toast: Option<u32>,
    /// Offers the new version, with buttons.
    pub update: bool,
}

#[derive(Debug)]
pub enum JobState {
    Planning,
    /// Waiting for the user's decision about existing files.
    Asking(Plan),
    Running(Progress, Rate),
    /// Found unfinished from a previous run.
    Interrupted,
    Done(Outcome),
}

#[derive(Debug)]
pub struct Transfer {
    pub job: Job,
    pub state: JobState,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DlState {
    Active,
    Waiting,
    Paused,
    Failed,
    Done,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub done: u64,
    pub total: Option<u64>,
    pub rate: f64,
    pub state: DlState,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: u32,
    pub name: String,
    pub started: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Power {
    pub schemes: Vec<(u128, String)>,
    pub active: Option<u128>,
    /// Percent, on displays that Windows can dim.
    pub brightness: Option<u8>,
}

pub enum Event {
    /// Windows answered about holding its banners back.
    Quiet,
    Clip(crate::clip::Captured),
    Media(Media),
    Peak(f32),
    /// The flag tells whether the user should see a volume indicator.
    Audio(Audio, AudioChange),
    Power(Power),
    Sample(Sample),
    Toasts(Access, Vec<Toast>),
    Apps(Vec<AppEntry>),
    Icon(String, Option<Img>),
    Planned(u32, Plan),
    Progress(u32, Progress),
    Finished(u32, Outcome),
    Downloads(Vec<Download>),
    DownloadError(String),
    TaskStarted(Task),
    TaskEnded(u32, Option<u32>),
    LaunchFailed(String),
    Update(crate::update::Answer),
    Discord(Link),
    /// Title and text of a message.
    DiscordMessage(String, String),
    /// Discord did not do what a button asked for.
    DiscordRefused,
    /// What became of the files on the shelf.
    Shelf(Vec<(String, hub_core::shelf::Info)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AudioChange {
    #[default]
    None,
    Volume,
    Mic,
    Device,
}

pub enum MediaCmd {
    Toggle,
    Next,
    Prev,
    Seek(f64),
    Select(String),
    Visualize(bool),
    Refresh,
    Stop,
}
pub enum AudioCmd {
    Volume(f32),
    Mute(bool),
    MicVolume(f32),
    MicMute(bool),
    AppVolume(String, f32),
    AppMute(String, bool),
}
pub enum DiscordCmd {
    Connect,
    Forget,
    Mute(bool),
    Deafen(bool),
    Share,
    Leave,
    Play(Clip),
}
pub enum DlCmd {
    Add(String),
    Pause(String),
    Resume(String),
    Cancel(String),
}

/// Requests from panels to the application.
pub enum Cmd {
    Media(MediaCmd),
    Audio(AudioCmd),
    Discord(DiscordCmd),
    Brightness(u8),
    Scheme(u128),
    Open(WidgetId),
    Close,
    Settings(Option<usize>),
    /// Settings changed: apply and save.
    Apply,
    SaveTimers,
    SaveShelf,
    SaveClips,
    SaveReminders,
    ClipCopy(u64),
    ClipDelete(u64),
    ClipClear,
    ShelfOpen(String),
    ShelfReveal(String),
    ShelfCopyPaths,
    ShelfDrag(Vec<String>),
    ShelfAdd,
    /// Copy or move the shelf content to a folder the user picks.
    ShelfTransfer(hub_core::transfer::Op),
    JobRun(u32, Collision),
    JobCancel(u32),
    JobRemove(u32),
    JobResume(u32),
    Download(DlCmd),
    ToastDismiss(u32),
    ToastClear,
    ToastAccess,
    Launch(String, String, bool, String),
    LaunchApp(String),
    WantIcon(String),
    WantApps,
    Autostart(bool),
    Export,
    Import,
    PickShortcut(bool),
    OpenLogs,
    UpdateLook,
    UpdateInstall,
    /// Not now: ask again in a few days.
    UpdateLater,
    ClearData,
    ResetSettings,
    Quit,
}

/// Editable text of the panels and the settings window.
#[derive(Default)]
pub struct Forms {
    pub timer: String,
    pub timer_label: String,
    pub clip: String,
    pub app: String,
    pub url: String,
    pub remind: String,
    pub remind_time: String,
    pub block: String,
    pub exclude: String,
    pub link_name: String,
    pub link: String,
    pub discord: String,
    /// The panel shows sounds instead of people.
    pub sounds: bool,
    pub month: i32,
    pub day: Option<Date>,
    /// Hotkey field waiting for a key combination.
    pub capture: Option<usize>,
    pub confirm: Option<&'static str>,
    pub error: Option<(&'static str, String)>,
}

pub struct Model {
    pub s: Settings,
    pub lang: Lang,
    pub th: Theme,
    pub h24: bool,
    pub hub: HubMachine,
    /// The edge the hub is at right now, which differs from the setting during a drag.
    pub dock: Dock,
    pub acts: ActivityManager,
    pub notices: VecDeque<Notice>,
    pub update: crate::update::State,
    pub media: Media,
    pub peaks: VecDeque<f32>,
    pub audio: Audio,
    pub discord: Link,
    pub battery: Option<Battery>,
    pub power: Power,
    pub sample: Option<Sample>,
    pub cpu_hist: VecDeque<f32>,
    pub access: Access,
    pub toasts: Vec<Toast>,
    pub timers: Timers,
    pub clips: History,
    /// Result of the last clipboard search: text, state of the history, entries.
    pub found: Option<(String, u64, Vec<u64>)>,
    pub thumbs: HashMap<u64, Option<Img>>,
    pub shelf: Shelf,
    pub transfers: Vec<Transfer>,
    pub downloads: Vec<Download>,
    pub tasks: Vec<Task>,
    pub reminders: Reminders,
    pub apps: Option<Vec<AppEntry>>,
    /// `None` while the icon is being loaded.
    pub icons: HashMap<String, Option<Img>>,
    pub autostart: bool,
    pub hotkey_errors: [bool; 3],
    pub forms: Forms,
    pub cmds: Vec<Cmd>,
}

impl Model {
    pub fn t(&self, k: &str) -> &'static str {
        hub_core::i18n::tr(self.lang, k)
    }
    pub fn go(&mut self, c: Cmd) {
        self.cmds.push(c);
    }
    pub fn voice(&self) -> Option<&Voice> {
        match &self.discord {
            Link::On(v) => Some(v),
            _ => None,
        }
    }
    /// Picture of someone in the voice channel, requested on first use.
    pub fn face(&mut self, p: &Person) -> Option<Img> {
        if p.avatar.is_empty() || !self.s.discord_avatars {
            return None;
        }
        self.icon(&format!("dc:{}", p.avatar))
    }
    /// The volume of the program whose media is shown. A program can have several
    /// controls; they are moved together.
    pub fn player_volume(&self) -> Option<Endpoint> {
        let s = self.media.now()?;
        let mine: Vec<&AppVolume> = self.audio.apps.iter().filter(|a| mixer::belongs(&a.owner, &a.name, &s.id, &s.app)).collect();
        Some(Endpoint { name: s.app.clone(), volume: mine.iter().map(|a| a.volume).reduce(f32::max)?, muted: mine.iter().all(|a| a.muted) })
    }
    /// Sets volume, silence or both for that program.
    pub fn set_player(&mut self, volume: Option<f32>, muted: Option<bool>) {
        let Some(s) = self.media.now().cloned() else { return };
        for a in self.audio.apps.iter_mut().filter(|a| mixer::belongs(&a.owner, &a.name, &s.id, &s.app)) {
            if let Some(v) = volume {
                a.volume = v;
                self.cmds.push(Cmd::Audio(AudioCmd::AppVolume(a.key.clone(), v)));
            }
            if let Some(m) = muted.filter(|m| *m != a.muted) {
                a.muted = m;
                self.cmds.push(Cmd::Audio(AudioCmd::AppMute(a.key.clone(), m)));
            }
        }
    }
    /// Shell icon for a path or application, requested on first use.
    pub fn icon(&mut self, key: &str) -> Option<Img> {
        if let Some(i) = self.icons.get(key) {
            return i.clone();
        }
        if self.icons.len() > 300 {
            self.icons.clear();
        }
        self.icons.insert(key.into(), None);
        self.go(Cmd::WantIcon(key.into()));
        None
    }
    /// Widgets offered as tabs, in the user's order.
    /// The tab whose summary the capsule keeps, unless its own activity says more.
    pub fn glance_tab(&self) -> Option<WidgetId> {
        let w = self.kept_tab().filter(|w| !self.acts.has(*w))?;
        if self.acts.primary().is_some_and(|a| a.expires_at.is_some()) {
            return None;
        }
        match w {
            WidgetId::System | WidgetId::Calendar => true,
            WidgetId::Audio => self.audio.output.is_some(),
            WidgetId::Media => self.media.now().is_some(),
            WidgetId::Notifications => !self.toasts.is_empty(),
            // Nothing to summarise: the clock, or whatever is going on.
            _ => false,
        }
        .then_some(w)
    }
    pub fn kept_tab(&self) -> Option<WidgetId> {
        self.s.last_tab.filter(|w| self.s.idle == hub_core::config::IdleContent::LastTab && self.tabs().contains(w))
    }
    pub fn tabs(&self) -> Vec<WidgetId> {
        self.s.widgets.iter().filter(|w| w.enabled && w.in_hub && w.id.descriptor().has_panel).map(|w| w.id).collect()
    }
}
