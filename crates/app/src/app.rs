//! The application: windows, message loop, and the wiring between integrations,
//! state machine and interface.
use crate::model::Event;
use crate::{audio, clip, disk, drop::{self, DropEvent}, gfx::*, jobs, media, model::*, notif, panels, quiet, settings, shell::{self, Pick}, sound, system, uia, ui::*, update, win::{self, *}};
use hub_core::{
    activity::Activity, anim::{Motion, Spring}, brand, clipboard::{Added, Content, Limits}, config::*, format as f, hotkey::Hotkey,
    i18n::Lang, machine::{HubState, Input}, position::{self, Dock, MonitorChoice}, store, theme::{Color, Theme}, timers::{Kind, Timers},
    transfer::{Collision, Job, Op, Rate}, widgets::WidgetId,
};
use std::{cell::RefCell, collections::VecDeque, path::PathBuf, sync::{atomic::{AtomicBool, AtomicIsize, Ordering}, mpsc::{Receiver, SyncSender}, Arc}, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{DataExchange::*, Ole::*, Power::*, SystemServices::*, Threading::*},
        UI::{Accessibility::*, Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const HUB_CLASS: PCWSTR = w!("DynamicHub.Capsule");
const SHADOW_CLASS: PCWSTR = w!("DynamicHub.Shadow");
const SETTINGS_CLASS: PCWSTR = w!("DynamicHub.Settings");
const SHADOW_MARGIN: f32 = 22.0;
/// NIN_SELECT and NIN_KEYSELECT, as unsigned message values.
const TRAY_SELECT: u32 = WM_USER;
const TRAY_KEYSELECT: u32 = WM_USER + 1;
const T_WAKE: usize = 1;
const T_FULL: usize = 2;
const T_PLACE: usize = 3;
const T_FRAME: usize = 4;
const T_CONFINED: usize = 5;
/// How far the notch flares out along the edge.
const EAR: f32 = 14.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// The message the main loop is handling.
    static CURRENT: std::cell::Cell<(isize, u32)> = const { std::cell::Cell::new((0, 0)) };
}
type Later = Box<dyn FnOnce()>;

/// Runs with the application borrowed, then runs whatever must happen without the
/// borrow (modal loops re-enter the window procedure). `None` when re-entered.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    let out = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)));
    loop {
        let next = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().and_then(|a| a.later.pop_front())));
        match next {
            Some(l) => l(),
            None => return out,
        }
    }
}

/// The capsule while the mouse holds it.
struct Drag {
    /// Where it was grabbed, as a share of its size.
    hold: (f32, f32),
    /// Logical distance from the left, right and top at which it takes to that edge.
    reach: (f32, f32, f32),
    dock: Dock,
    /// Pointer in the last frame.
    at: POINT,
}

struct Hub {
    hwnd: HWND,
    shadow: HWND,
    surf: Surface,
    shade: Surface,
    ui: UiState,
    w: Spring,
    h: Spring,
    vis: Spring,
    fade: Spring,
    state: HubState,
    key: String,
    prev: Option<HubState>,
    shade_key: [i32; 9],
    dirty: bool,
    shown: bool,
    scale: f32,
    last: Option<Instant>,
    frames: (u32, f32, f32),
    first: Option<Instant>,
    /// Refresh rate of the display the capsule is on.
    hz: u32,
    drag: Option<Drag>,
    /// Middle of the capsule on the screen, as last shown and without `slip`.
    mid: (i32, i32),
    mid_h: i32,
    /// Distance still to travel after being let go or turned, in pixels.
    slip: [Spring; 2],
    /// The mouse goes through to the program below, as asked for and as set.
    through: bool,
    passing: bool,
    /// The place changed: travel there instead of jumping.
    glide: bool,
    /// Attached to the edge like a notch, from 0 to 1.
    ear: Spring,
    /// How strongly the colours of the artwork show, and their change from one to the next.
    tint: Spring,
    tones: [[Color; 2]; 2],
    turn: Spring,
    /// The capsule within its window, which also holds flares and bubbles.
    body: R,
}

struct SettingsWin {
    hwnd: HWND,
    surf: Surface,
    ui: UiState,
    st: settings::State,
    dirty: bool,
    last: Option<Instant>,
    scale: f32,
}

struct App {
    g: Gfx,
    m: Model,
    hub: Hub,
    set: Option<SettingsWin>,
    bus: Bus,
    rx: Receiver<Event>,
    media: Option<SyncSender<MediaCmd>>,
    audio: Option<audio::Handle>,
    notif: Option<SyncSender<notif::Msg>>,
    /// Build machines have no sound device: the volume of one program is made up.
    test_volume: bool,
    /// Permission was asked for, or its absence mentioned, since the program started.
    notif_asked: bool,
    /// The user just asked for notifications and has not seen an outcome yet.
    notif_wanted: bool,
    sys: SyncSender<system::Msg>,
    shell: SyncSender<shell::Want>,
    dl: Option<SyncSender<DlCmd>>,
    /// How often the system is sampled, while something shows it.
    sampling: Option<u32>,
    /// Whether Windows' own banners should be held back; unknown before the first frame.
    quiet: Option<bool>,
    visual: bool,
    clip_on: bool,
    tray: bool,
    hotkeys: [String; 3],
    notice_until: Option<u64>,
    collapse_at: Option<u64>,
    hover_at: Option<u64>,
    save_at: Option<u64>,
    media_paused: Option<u64>,
    back_to: Option<HWND>,
    modal: bool,
    /// Turned off for this session with the hotkey or tray, without changing settings.
    hidden: bool,
    next_job: u32,
    resuming: Vec<u32>,
    wants_apps: bool,
    seen_toasts: Option<Vec<u32>>,
    high_surrogate: Option<u16>,
    trace: bool,
    low_warned: bool,
    /// The panel opened by itself, without taking the keyboard, and closes by itself.
    unasked: bool,
    /// A shelf file may be left from when keeping it was switched on.
    shelf_file: bool,
    /// Offer an update that does not exist, to see the question on a test machine.
    test_update: bool,
    /// Next look for a new version, and what the last one found.
    update_at: Option<u64>,
    found: Option<update::Found>,
    update_asked: bool,
    /// The user has not been asked about it yet.
    offer: bool,
    /// Title and text of the notice whose time is running.
    reading: Option<(String, String)>,
    later: VecDeque<Later>,
}

pub fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    unsafe {
        // One instance per session; a second start talks to the first.
        let _m = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{}.Instance", brand::ID)))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // The first instance may still be creating its window.
            for _ in 0..30 {
                if let Ok(h) = FindWindowW(HUB_CLASS, None) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let (m, w) = if has("--quit") { (WM_CLOSE, 0) } else { (WM_SHOW, has("--settings") as usize) };
                    post(h.0 as isize, m, w, 0);
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return Ok(());
        }
        if has("--quit") {
            // After a crash there is nobody else to do this.
            quiet::release();
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;
        let app = App::new(&args)?;
        let hub = app.hub.hwnd;
        APP.with(|a| *a.borrow_mut() = Some(app));
        with(|a| a.start(has("--startup"), has("--settings")));
        drop::register(hub, |e| {
            with(|a| a.dropped(e));
        });
        foreground_hooks(hub);
        let pace = Pace::new();
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    APP.with(|a| a.borrow_mut().take());
                    OleUninitialize();
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                CURRENT.set((msg.hwnd.0 as isize, msg.message));
                DispatchMessageW(&msg);
                CURRENT.set((0, 0));
            }
            let began = Instant::now();
            if with(|a| a.frame()).unwrap_or(false) {
                // `DwmFlush` would wait for the frame after next; this keeps every one.
                let hz = with(|a| a.hub.hz).unwrap_or(60).clamp(30, 500);
                pace.until(began + std::time::Duration::from_secs(1) / hz);
            } else {
                let _ = WaitMessage();
            }
        }
    }
}

// ----- foreground tracking: out-of-context events, nothing is injected -----

static HUB: AtomicIsize = AtomicIsize::new(0);
static MOVE_HOOK: AtomicIsize = AtomicIsize::new(0);
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == 0 {
        watch_moves(h);
        post(HUB.load(Ordering::Relaxed), WM_FULLSCREEN, 0, 0);
    }
}
unsafe extern "system" fn on_move(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == 0 && h == GetForegroundWindow() && !MOVE_PENDING.swap(true, Ordering::Relaxed) {
        post(HUB.load(Ordering::Relaxed), WM_FULLSCREEN, 1, 0);
    }
}
/// Size changes are only observed for the program in front.
fn watch_moves(h: HWND) {
    unsafe {
        let old = MOVE_HOOK.swap(0, Ordering::Relaxed);
        if old != 0 {
            let _ = UnhookWinEvent(HWINEVENTHOOK(old as _));
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid != 0 && pid != GetCurrentProcessId() {
            let k = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_move), pid, 0, WINEVENT_OUTOFCONTEXT);
            MOVE_HOOK.store(k.0 as isize, Ordering::Relaxed);
        }
    }
}
fn foreground_hooks(hub: HWND) {
    HUB.store(hub.0 as isize, Ordering::Relaxed);
    unsafe {
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        watch_moves(GetForegroundWindow());
        post(hub.0 as isize, WM_FULLSCREEN, 0, 0);
    }
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    unsafe { GetClassNameW(h, &mut b) };
    from_wide(&b)
}

unsafe extern "system" fn hub_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_GETOBJECT {
        if let Some(r) = uia::get_object(h, w, l) {
            return r;
        }
    }
    let r = with(|a| a.hub_msg(h, msg, w, l));
    // Dialogs, menus and moving a window run loops of their own, which know nothing of
    // our frames. The hub keeps living meanwhile.
    if matches!(msg, WM_BUS | WM_TIMER) && CURRENT.get() != (h.0 as isize, msg) && with(|a| a.frame()).unwrap_or(false) {
        SetTimer(Some(h), T_FRAME, 10, None);
    }
    match r {
        Some(Some(r)) => r,
        None if matches!(msg, WM_BUS | WM_TIMER | WM_HOTKEY | WM_CLIPBOARDUPDATE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_FULLSCREEN) => {
            // Arrived during a nested call: handle it right afterwards.
            if msg != WM_TIMER && APP.with(|a| a.try_borrow().map_or(true, |a| a.is_some())) {
                let _ = PostMessageW(Some(h), msg, w, l);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

unsafe extern "system" fn settings_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_GETOBJECT {
        if let Some(r) = uia::get_object(h, w, l) {
            return r;
        }
    }
    match with(|a| a.settings_msg(h, msg, w, l)) {
        Some(Some(r)) => r,
        _ => DefWindowProcW(h, msg, w, l),
    }
}

unsafe extern "system" fn plain_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, w, l)
}

fn xy(l: LPARAM) -> (f32, f32) {
    ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16 & 0xFFFF) as i16 as f32)
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

impl App {
    fn new(args: &[String]) -> Result<Self> {
        let g = Gfx::new()?;
        let (s, loaded) = Settings::load(&file("settings.json"));
        // The permission for Discord that versions 1.4 and 1.5 kept.
        let _ = std::fs::remove_file(file("discord.bin"));
        LOGGING.store(s.logging, Ordering::Relaxed);
        log("app", format_args!("{} {} on {}, settings {loaded:?}", brand::PRODUCT, brand::VERSION, windows_version()));
        let (bus, rx) = Bus::new();
        unsafe {
            for (c, p) in [(HUB_CLASS, hub_proc as unsafe extern "system" fn(_, _, _, _) -> _), (SHADOW_CLASS, plain_proc), (SETTINGS_CLASS, settings_proc)] {
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    // Redrawn as a whole while the user pulls at its frame.
                    style: if c == SETTINGS_CLASS { CS_HREDRAW | CS_VREDRAW } else { Default::default() },
                    lpfnWndProc: Some(p),
                    hInstance: hinst(),
                    hIcon: LoadIconW(Some(hinst()), PCWSTR(1 as _)).unwrap_or_default(),
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    lpszClassName: c,
                    ..Default::default()
                };
                if RegisterClassExW(&wc) == 0 {
                    return Err(Error::from_thread());
                }
            }
            let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
            let name = HSTRING::from(brand::PRODUCT);
            let shadow = CreateWindowExW(ex | WS_EX_TRANSPARENT, SHADOW_CLASS, w!(""), WS_POPUP, 0, 0, 10, 10, None, None, Some(hinst()), None)?;
            let hwnd = CreateWindowExW(ex, HUB_CLASS, &name, WS_POPUP, 0, 0, 10, 10, None, None, Some(hinst()), None)?;
            Bus::attach(hwnd);
            uia::attach(hwnd, brand::PRODUCT);
            let th = Theme::new(true, Color::hex(0x8DA8F8));
            let m = Model {
                lang: Lang::En,
                th,
                h24: true,
                hub: Default::default(),
                dock: s.dock,
                tinted: false,
                acts: Default::default(),
                notices: Default::default(),
                update: if update::from_store() || args.iter().any(|a| a == "--test-update") { update::State::Unknown } else { Default::default() },
                media: Default::default(),
                peaks: Default::default(),
                audio: Audio { apps: if args.iter().any(|a| a == "--test-volume") { vec![AppVolume { key: "test".into(), owner: hub_core::mixer::Owner { exe: "media_session.exe".into(), id: String::new() }, volume: 0.6, ..Default::default() }] } else { vec![] }, ..Default::default() },
                battery: system::battery(),
                power: Default::default(),
                sample: None,
                cpu_hist: Default::default(),
                access: Access::Unknown,
                toasts: vec![],
                timers: store::load::<Timers>(&file("timers.json")).0,
                clips: Default::default(),
                found: None,
                thumbs: Default::default(),
                shelf: if s.shelf_persist { store::load(&file("shelf.json")).0 } else { Default::default() },
                transfers: vec![],
                downloads: vec![],
                tasks: vec![],
                reminders: store::load(&file("reminders.json")).0,
                apps: None,
                icons: Default::default(),
                autostart: autostart(),
                hotkey_errors: [false; 3],
                forms: Default::default(),
                cmds: vec![],
                s,
            };
            let hub = Hub {
                hwnd,
                shadow,
                surf: Surface::new(&g, 420, 60)?,
                shade: Surface::new(&g, 480, 120)?,
                ui: Default::default(),
                w: Spring::new(m.s.idle_width * 0.6),
                h: Spring::new(30.0),
                vis: Spring::new(0.0),
                fade: Spring::new(1.0),
                state: HubState::Hidden,
                key: String::new(),
                prev: None,
                shade_key: [0; 9],
                dirty: true,
                shown: false,
                scale: 1.0,
                last: None,
                frames: (0, 0.0, 0.0),
                first: None,
                hz: 60,
                drag: None,
                through: false,
                passing: false,
                mid: (0, 0),
                mid_h: 0,
                slip: [Spring::new(0.0); 2],
                ear: Spring::new(0.0),
                tint: Spring::new(0.0),
                tones: [[Color::hex(0); 2]; 2],
                turn: Spring::new(1.0),
                body: R::default(),
                glide: false,
            };
            Ok(Self {
                g,
                m,
                hub,
                set: None,
                sys: system::start(bus.clone()),
                shell: shell::start(bus.clone()),
                bus,
                rx,
                media: None,
                audio: None,
                notif: None,
                test_volume: args.iter().any(|a| a == "--test-volume"),
                dl: None,
                sampling: None,
                quiet: None,
                visual: false,
                clip_on: false,
                tray: false,
                hotkeys: Default::default(),
                notice_until: None,
                collapse_at: None,
                hover_at: None,
                // A recovered file is written back, so the next start finds it whole.
                save_at: matches!(loaded, store::Loaded::Recovered | store::Loaded::Reset).then(now),
                media_paused: None,
                back_to: None,
                modal: false,
                hidden: false,
                next_job: 1,
                resuming: vec![],
                wants_apps: false,
                seen_toasts: None,
                high_surrogate: None,
                trace: args.iter().any(|a| a == "--trace-frames"),
                low_warned: false,
                unasked: false,
                shelf_file: true,
                notif_asked: false,
                notif_wanted: false,
                test_update: args.iter().any(|a| a == "--test-update"),
                update_at: None,
                found: None,
                update_asked: false,
                offer: false,
                reading: None,
                later: Default::default(),
            })
        }
    }

    fn start(&mut self, at_login: bool, show_settings: bool) {
        unsafe {
            let h = HANDLE(self.hub.hwnd.0);
            let _ = RegisterPowerSettingNotification(h, &GUID_BATTERY_PERCENTAGE_REMAINING, DEVICE_NOTIFY_WINDOW_HANDLE);
            let _ = RegisterPowerSettingNotification(h, &GUID_POWER_SAVING_STATUS, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        self.hidden = self.m.s.start_hidden && at_login;
        self.update_at = (self.m.update != update::State::None).then(|| {
            // Not again on the same day, however often the computer starts.
            let since = unix().saturating_sub(self.m.s.update_looked);
            now() + if self.test_update { 1500 } else { update::DAY_MS.saturating_sub(since).max(update::FIRST_MS) }
        });
        self.probe_shelf();
        let jobs: Vec<Job> = store::load(&file("transfers.json")).0;
        self.next_job = jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        self.m.transfers = jobs.into_iter().map(|job| Transfer { job, state: JobState::Interrupted, cancel: Default::default() }).collect();
        self.apply(false);
        self.due();
        if !self.m.s.onboarded {
            self.open_settings(None, true);
        } else if show_settings {
            self.open_settings(Some(0), false);
        }
    }

    // ----- settings -----

    fn retheme(&mut self) {
        let s = &self.m.s;
        self.m.th = if win::high_contrast() {
            Theme::high_contrast(sys_color(COLOR_WINDOW), sys_color(COLOR_WINDOWTEXT), sys_color(COLOR_HIGHLIGHT), sys_color(COLOR_HIGHLIGHTTEXT), sys_color(COLOR_GRAYTEXT))
        } else {
            use hub_core::theme::Appearance::*;
            let dark = match s.appearance { Dark => true, Light => false, System => system_dark() };
            Theme::new(dark, Color::parse(&s.accent).unwrap_or(Color::hex(0x8DA8F8)))
        };
        self.m.lang = match s.language {
            Language::En => Lang::En,
            Language::Tr => Lang::Tr,
            Language::System => if system_turkish() { Lang::Tr } else { Lang::En },
        };
        self.m.h24 = match s.time_format { TimeFormat::H24 => true, TimeFormat::H12 => false, TimeFormat::System => system_h24() };
        if let Some(w) = &self.set {
            let v = BOOL::from(self.m.th.dark);
            let t = HSTRING::from(format!("{} – {}", self.m.t("settings"), brand::PRODUCT));
            unsafe {
                let _ = DwmSetWindowAttribute(w.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const v).cast(), 4);
                let _ = SetWindowTextW(w.hwnd, &t);
            }
        }
        self.redraw();
    }

    fn motion(&self) -> Motion {
        Motion::new(self.m.s.speed, self.m.s.reduced_motion || !animations_enabled())
    }

    fn redraw(&mut self) {
        self.hub.dirty = true;
        if let Some(s) = &mut self.set {
            s.dirty = true;
        }
    }

    /// Brings every integration in line with the settings.
    fn apply(&mut self, save: bool) {
        self.m.s.sanitize();
        LOGGING.store(self.m.s.logging, Ordering::Relaxed);
        self.retheme();
        if save {
            self.save_at = Some(now() + 500);
        }
        self.m.hub.dnd = self.m.s.dnd;
        self.m.hub.hidden = !self.m.s.enabled || self.hidden;
        self.fullscreen();
        let on = |w| self.m.s.on(w);
        let (media_on, audio_on, notif_on, clip_on) = (on(WidgetId::Media), on(WidgetId::Audio) || on(WidgetId::Quick) || on(WidgetId::Media), on(WidgetId::Notifications), on(WidgetId::Clipboard));
        match (&self.media, media_on) {
            (None, true) => self.media = Some(media::start(self.bus.clone())),
            (Some(t), false) => {
                let _ = t.try_send(MediaCmd::Stop);
                self.media = None;
                self.m.media = Default::default();
                self.visual = false;
            }
            _ => {}
        }
        match (&self.audio, audio_on) {
            (None, true) => self.audio = Some(audio::start(self.bus.clone())),
            (Some(a), false) => {
                a.stop();
                self.audio = None;
                self.m.audio = Default::default();
            }
            _ => {}
        }
        match (&self.notif, notif_on) {
            (None, true) => self.notif = Some(notif::start(self.bus.clone())),
            (Some(n), false) => {
                let _ = n.try_send(notif::Msg::Stop);
                self.notif = None;
                self.m.toasts.clear();
                self.seen_toasts = None;
                self.m.access = Access::Unknown;
            }
            _ => {}
        }
        if clip_on != self.clip_on {
            self.clip_on = clip_on;
            unsafe {
                if clip_on {
                    self.m.clips = clip::load();
                    let _ = AddClipboardFormatListener(self.hub.hwnd);
                } else {
                    let _ = RemoveClipboardFormatListener(self.hub.hwnd);
                    self.m.clips = Default::default();
                    self.m.thumbs.clear();
                }
            }
        }
        if clip_on {
            self.prune_clips();
        }
        if self.m.s.on(WidgetId::Transfers) && self.dl.is_none() {
            self.dl = Some(jobs::start_downloads(self.bus.clone()));
        }
        // An open panel whose widget was switched off closes.
        if self.m.hub.panel().is_some_and(|p| !self.m.s.on(p)) {
            self.close_panel();
        }
        self.apply_hotkeys();
        // Explorer answers slowly, and this runs for every step of every slider.
        if self.tray != self.m.s.tray_icon {
            self.apply_tray();
        }
        if self.m.s.shelf_persist {
            if !std::mem::replace(&mut self.shelf_file, true) {
                self.save("shelf");
            }
        } else if std::mem::take(&mut self.shelf_file) {
            disk::later(|| store::remove(&file("shelf.json")));
        }
        self.sync();
    }

    fn apply_hotkeys(&mut self) {
        let want = [self.m.s.hotkey_hub.clone(), self.m.s.hotkey_clipboard.clone(), self.m.s.hotkey_hide.clone()];
        for (i, k) in want.into_iter().enumerate() {
            let k = if i == 1 && !self.clip_on { String::new() } else { k };
            if self.hotkeys[i] == k {
                continue;
            }
            unsafe {
                let _ = UnregisterHotKey(Some(self.hub.hwnd), i as i32 + 1);
                self.m.hotkey_errors[i] = false;
                if let Some(h) = Hotkey::parse(&k) {
                    let mut m = MOD_NOREPEAT;
                    for (on, f) in [(h.ctrl, MOD_CONTROL), (h.alt, MOD_ALT), (h.shift, MOD_SHIFT), (h.win, MOD_WIN)] {
                        if on {
                            m |= f;
                        }
                    }
                    self.m.hotkey_errors[i] = RegisterHotKey(Some(self.hub.hwnd), i as i32 + 1, m, h.vk as u32).is_err();
                    if self.m.hotkey_errors[i] {
                        log("hotkey", format_args!("{k} is used by another program"));
                    }
                }
            }
            self.hotkeys[i] = k;
        }
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hub.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        let i = if taskbar_dark() { 2 } else { 3 };
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            if let Ok(h) = LoadImageW(Some(hinst()), PCWSTR(i as _), IMAGE_ICON, x, y, LR_SHARED) {
                d.hIcon = HICON(h.0);
            }
        }
        copy_wide(&mut d.szTip, brand::PRODUCT);
        d
    }

    fn apply_tray(&mut self) {
        unsafe {
            let mut d = self.tray_data();
            if self.m.s.tray_icon {
                if !self.tray || !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
                    self.tray = Shell_NotifyIconW(NIM_ADD, &d).as_bool();
                    d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
                }
            } else if self.tray {
                let _ = Shell_NotifyIconW(NIM_DELETE, &d);
                self.tray = false;
            }
        }
    }

    /// Native Windows notification, for moments when the capsule itself is hidden.
    fn balloon(&self, title: &str, body: &str) {
        if self.tray {
            let mut d = self.tray_data();
            d.uFlags |= NIF_INFO;
            d.dwInfoFlags = NIIF_USER | NIIF_NOSOUND;
            copy_wide(&mut d.szInfoTitle, title);
            // An empty text would remove the notification instead of showing it.
            copy_wide(&mut d.szInfo, if body.is_empty() { brand::PRODUCT } else { body });
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }
    }

    fn tray_menu(&mut self) {
        let items = [
            (1usize, self.m.t("open_hub"), false),
            (2, self.m.t(if self.m.hub.hidden { "tray.show" } else { "tray.hide" }), false),
            (3, self.m.t("dnd"), self.m.s.dnd),
            (0, "", false),
            (4, self.m.t("settings"), false),
            (5, self.m.t("tray.quit"), false),
        ];
        let h = self.hub.hwnd;
        self.later.push_back(Box::new(move || unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (i, t, on) in items {
                let fl = if i == 0 { MF_SEPARATOR } else if on { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, fl, i, &HSTRING::from(t));
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(h);
            let c = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, None, h, None);
            let _ = DestroyMenu(menu);
            with(|a| match c.0 {
                1 => a.open_default(),
                2 => a.toggle_hidden(),
                3 => {
                    a.m.s.dnd = !a.m.s.dnd;
                    a.apply(true);
                }
                4 => a.open_settings(Some(0), false),
                5 => a.exec(Cmd::Quit),
                _ => {}
            });
        }));
    }

    fn toggle_hidden(&mut self) {
        if !self.m.s.enabled {
            self.m.s.enabled = true;
            self.hidden = false;
        } else {
            self.hidden = !self.hidden;
        }
        if self.hidden {
            self.close_panel();
        }
        self.apply(true);
    }

    // ----- activities -----

    fn post(&mut self, key: &str, w: WidgetId, ttl: Option<u64>) {
        let t = now();
        let is_new = self.m.acts.primary().is_none_or(|a| a.key != key);
        let p = self.m.s.widget(w).priority;
        self.m.acts.post(Activity { key: key.into(), widget: w, priority: p, expires_at: ttl.map(|x| t + x) }, t);
        if is_new && self.m.s.auto_expand && ttl.is_none() && w != WidgetId::Shelf && self.m.acts.primary().is_some_and(|a| a.key == key) {
            self.m.hub.activities = self.m.acts.len();
            self.m.hub.input(Input::Expand);
            self.collapse_at = Some(t + self.m.s.expire_secs as u64 * 1000);
        }
        self.hub.dirty = true;
    }

    fn flash(&mut self, key: &str, w: WidgetId) {
        // The open panel already shows the change.
        if self.m.s.on(w) && self.m.hub.panel().is_none() {
            self.post(key, w, Some(self.m.s.expire_secs as u64 * 1000));
        }
    }

    /// Derives the persistent activities from the model.
    fn sync(&mut self) {
        let t = now();
        let on = |a: &Self, w| a.m.s.on(w);
        let playing = self.m.media.now().map(|s| s.playing);
        if on(self, WidgetId::Media) && playing == Some(true) {
            self.media_paused = None;
            self.keep("media", WidgetId::Media, true);
        } else if playing == Some(false) && self.m.acts.primary().is_some_and(|a| a.key == "media") || self.media_paused.is_some() && playing.is_some() {
            // Paused music stays briefly, so it can be resumed from the capsule.
            if self.media_paused.is_none() {
                self.media_paused = Some(t);
                self.post("media", WidgetId::Media, Some(20_000));
            }
        } else {
            self.media_paused = None;
            self.keep("media", WidgetId::Media, false);
        }
        self.keep("timers", WidgetId::Timers, on(self, WidgetId::Timers) && (!self.m.timers.list.is_empty() || self.m.timers.stopwatch.running()));
        self.keep("shelf", WidgetId::Shelf, on(self, WidgetId::Shelf) && !self.m.shelf.items.is_empty());
        let busy = self.m.transfers.iter().any(|x| matches!(x.state, JobState::Running(..)))
            || self.m.downloads.iter().any(|d| matches!(d.state, DlState::Active | DlState::Waiting))
            || !self.m.tasks.is_empty();
        self.keep("transfers", WidgetId::Transfers, on(self, WidgetId::Transfers) && busy);
        for w in [WidgetId::Audio, WidgetId::Battery] {
            if !on(self, w) {
                self.m.acts.remove_widget(w, t);
            }
        }
        self.redraw();
    }
    fn keep(&mut self, key: &str, w: WidgetId, on: bool) {
        if on {
            self.post(key, w, None);
        } else {
            self.m.acts.remove(key, now());
        }
    }

    /// How long the notice in front stays; a question needs time for an answer.
    fn reading_ms(&self) -> u64 {
        let s = self.m.s.notify_secs as u64;
        1000 * if self.m.notices.front().is_some_and(|n| n.update) { s.max(30) } else { s }
    }

    fn notify(&mut self, n: Notice) {
        if self.m.s.dnd && !n.important {
            return;
        }
        // Over a game the hub shows itself for this.
        let over = self.m.hub.over && self.hub.state == HubState::Suppressed;
        if n.important && !self.hub.state.visible() && !over {
            self.balloon(&n.title, &n.body);
        }
        if self.m.notices.len() >= 20 {
            self.m.notices.pop_back();
        }
        // Important ones go right behind the one being read.
        let at = if n.important { self.m.notices.len().min(1) } else { self.m.notices.len() };
        self.m.notices.insert(at, n);
        if self.notice_until.is_none() {
            self.notice_until = Some(now() + self.reading_ms());
        }
        self.hub.dirty = true;
    }

    fn own(&mut self, icon: &'static str, title: String, body: String, open: Option<WidgetId>, important: bool) {
        self.notify(Notice { icon, image: None, source: brand::PRODUCT.into(), title, body, open, important, toast: None, update: false });
        if important && self.m.s.sounds {
            sound::play(self.m.s.sound, self.m.s.sound_volume);
        }
    }

    // ----- new versions -----

    /// `asked`: by the user just now, who wants to hear about a failure too.
    fn look_for_update(&mut self, asked: bool) {
        if self.m.update.installing() {
            return;
        }
        self.update_asked = asked;
        // Until the answer comes, this is when to stop waiting for it.
        self.update_at = Some(now() + update::PATIENCE_MS);
        self.m.update = update::State::Looking;
        update::look(&self.bus, self.hub.hwnd);
        self.redraw();
    }

    /// Asks about the new version once nothing else has the user's attention.
    fn offer_update(&mut self) {
        let free = matches!(self.hub.state, HubState::Idle | HubState::Compact | HubState::Multiple);
        if !self.offer || !free || self.m.s.dnd || self.set.is_some() || self.hub.drag.is_some() || !self.m.notices.is_empty() {
            return;
        }
        self.offer = false;
        let (title, body) = (self.m.t("up.new").into(), self.m.t("up.ask").into());
        self.notify(Notice { icon: "download", image: None, source: brand::PRODUCT.into(), title, body, open: None, important: false, toast: None, update: true });
    }

    fn updated(&mut self, a: update::Answer) {
        use update::{Answer, State};
        if !matches!(a, Answer::Progress(_)) {
            self.update_at = Some(now() + update::DAY_MS);
            if self.m.update.installing() && self.m.hub.panel().is_none() {
                self.activatable(false);
            }
        }
        match a {
            Answer::Checked(found) => {
                if self.m.update.installing() {
                    return;
                }
                self.found = found;
                if self.found.is_some() || self.test_update {
                    self.m.update = State::Available;
                    self.offer = unix() >= self.m.s.update_after;
                } else {
                    self.m.update = State::Current;
                    self.m.s.update_looked = unix();
                    self.save_at = Some(now() + 500);
                }
            }
            Answer::Progress(p) => {
                if self.m.update.installing() {
                    self.m.update = State::Installing(p.clamp(0.0, 1.0));
                }
            }
            Answer::Cancelled => self.m.update = State::Available,
            Answer::Done => {
                self.found = None;
                self.m.update = State::Current;
                let (t, d) = (self.m.t("up.done").into(), self.m.t("up.done.d").into());
                self.own("check", t, d, None, false);
            }
            Answer::Failed if self.m.update.installing() => {
                self.m.update = State::Failed;
                let t = self.m.t("up.failed").into();
                self.own("triangle-alert", t, String::new(), None, true);
                self.exec(Cmd::Launch(update::PAGE.into(), String::new(), false, "Microsoft Store".into()));
            }
            Answer::Failed if self.test_update => self.updated(Answer::Checked(None)),
            Answer::Failed => {
                self.update_at = Some(now() + update::RETRY_MS);
                // What was found earlier is still there, and nobody needs to hear about a look of ours that failed.
                self.m.update = if self.found.is_some() { State::Available } else if self.update_asked { State::Failed } else { State::Unknown };
            }
        }
    }

    /// Windows lets only a window that may come to the front show its dialogs there.
    fn activatable(&self, on: bool) {
        unsafe {
            let (h, no) = (self.hub.hwnd, WS_EX_NOACTIVATE.0 as isize);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, if on { ex & !no } else { ex | no });
        }
    }

    /// Everything that depends on time having passed.
    fn due(&mut self) {
        let t = now();
        self.m.acts.tick(t);
        for d in self.m.timers.take_finished(unix()) {
            let name = panels::timer_name(&self.m, d.kind, &d.label);
            let (title, body) = match d.kind {
                Kind::Countdown => (self.m.t("timer.done").replace("{}", &name), f::duration(d.total / 1000, self.m.lang)),
                Kind::Focus => {
                    let mins = self.m.timers.break_minutes(self.m.s.break_minutes);
                    self.m.timers.start(Kind::Break, mins as u64 * 60_000, "", unix());
                    (self.m.t("timer.focus.done").into(), self.m.t("timer.focus.done.d").replace("{}", &mins.to_string()))
                }
                Kind::Break => (self.m.t("timer.break.done").into(), self.m.t("timer.break.done.d").into()),
            };
            self.own("timer", title, body, Some(WidgetId::Timers), true);
            self.save("timers");
            self.sync();
        }
        for r in self.m.reminders.take_due(local().0.minutes()) {
            let when = f::when(hub_core::datetime::DateTime::from_minutes(r.at), local().0.date, self.m.h24, self.m.lang);
            self.own("calendar", r.title, when, Some(WidgetId::Calendar), true);
            self.save("reminders");
        }
        if self.update_at.is_some_and(|u| u <= t) {
            self.update_at = Some(t + update::DAY_MS);
            if self.m.update == update::State::Looking {
                self.updated(update::Answer::Failed);
            } else if self.m.s.update_check {
                self.look_for_update(false);
            }
        }
        if self.notice_until.is_some_and(|u| u <= t) {
            // Reading takes as long as it takes: hold while the pointer is on it.
            if self.hub.drag.is_some() || self.hub.ui.mouse.is_some() && self.hub.state == HubState::Notification {
                self.notice_until = Some(t + 1000);
            } else {
                let gone = self.m.notices.pop_front();
                self.notice_until = None;
                // The question was covered by a panel or hidden by a game: ask again afterwards.
                self.offer |= gone.is_some_and(|n| n.update) && self.hub.state != HubState::Notification;
            }
        }
        if self.collapse_at.is_some_and(|c| c <= t) {
            self.collapse_at = None;
            if self.hub.ui.mouse.is_none() {
                if self.m.hub.panel().is_none() {
                    self.m.hub.input(Input::CloseAll);
                } else if self.unasked {
                    self.close_panel();
                }
            }
        }
        if self.hover_at.is_some_and(|c| c <= t) {
            self.hover_at = None;
            self.m.hub.input(Input::Expand);
        }
        if self.save_at.is_some_and(|c| c <= t) {
            self.save("settings");
        }
        self.redraw();
    }

    fn save(&mut self, what: &'static str) {
        let m = &self.m;
        match what {
            "settings" => {
                self.save_at = None;
                disk::save(file("settings.json"), what, &m.s)
            }
            "timers" => disk::save(file("timers.json"), what, &m.timers),
            "reminders" => disk::save(file("reminders.json"), what, &m.reminders),
            "shelf" if m.s.shelf_persist => disk::save(file("shelf.json"), what, &m.shelf),
            "transfers" => {
                let j: Vec<&Job> = m.transfers.iter().filter(|t| !matches!(t.state, JobState::Done(_))).map(|t| &t.job).collect();
                disk::save(file("transfers.json"), what, &j)
            }
            _ => {}
        }
    }

    // ----- events from the integrations -----

    fn drain(&mut self) {
        Bus::draining();
        let batch: Vec<Event> = self.rx.try_iter().collect();
        if batch.is_empty() {
            return;
        }
        let mut quiet = true;
        for e in batch {
            quiet &= matches!(e, Event::Peak(_) | Event::Icon(..));
            self.event(e);
        }
        if quiet {
            self.hub.dirty = true;
        } else {
            self.sync();
        }
    }

    fn event(&mut self, e: Event) {
        match e {
            // Only the settings window shows it; every event redraws.
            Event::Quiet => {}
            Event::Clip(c) => self.captured(c),
            Event::Media(m) => self.m.media = m,
            Event::Peak(p) => {
                self.m.peaks.push_back(p);
                if self.m.peaks.len() > 16 {
                    self.m.peaks.pop_front();
                }
            }
            Event::Audio(a, c) => {
                // While a slider is held, the user's hand is the truth.
                let held = self.hub.ui.pressed.is_some();
                let first = self.m.audio == Audio::default();
                let old = std::mem::replace(&mut self.m.audio, a);
                if self.test_volume {
                    self.m.audio.apps = old.apps.clone();
                }
                if held {
                    if let (Some(n), Some(o)) = (&mut self.m.audio.output, old.output) {
                        n.volume = o.volume;
                    }
                    if let (Some(n), Some(o)) = (&mut self.m.audio.input, old.input) {
                        n.volume = o.volume;
                    }
                    for n in &mut self.m.audio.apps {
                        if let Some(o) = old.apps.iter().find(|o| o.key == n.key) {
                            n.volume = o.volume;
                        }
                    }
                }
                match c {
                    AudioChange::Volume => self.flash("volume", WidgetId::Audio),
                    AudioChange::Mic => self.flash("mic", WidgetId::Audio),
                    AudioChange::Device if !first => self.flash("device", WidgetId::Audio),
                    _ => {}
                }
            }
            Event::Power(p) => self.m.power = p,
            Event::Sample(s) => {
                self.m.cpu_hist.push_back(s.cpu);
                if self.m.cpu_hist.len() > 60 {
                    self.m.cpu_hist.pop_front();
                }
                self.m.sample = Some(s);
            }
            Event::Toasts(a, list) => self.toasts(a, list),
            Event::Apps(a) => {
                self.wants_apps = false;
                self.m.apps = Some(a);
            }
            Event::Icon(k, i) => {
                if let Some(id) = k.strip_prefix("clip:").and_then(|n| n.parse().ok()) {
                    self.m.thumbs.insert(id, i);
                } else {
                    self.m.icons.insert(k, i);
                }
            }
            Event::Planned(id, p) => {
                let resume = self.resuming.iter().position(|r| *r == id).map(|i| self.resuming.remove(i)).is_some();
                if let Some(t) = self.m.transfers.iter_mut().find(|t| t.job.id == id) {
                    let ask = !resume && !p.collisions.is_empty();
                    t.state = JobState::Asking(p);
                    if ask {
                        self.open(WidgetId::Transfers);
                    } else {
                        self.job_run(id, Collision::Skip);
                    }
                }
            }
            Event::Progress(id, p) => {
                if let Some(JobState::Running(o, r)) = self.m.transfers.iter_mut().find(|t| t.job.id == id).map(|t| &mut t.state) {
                    r.update(now(), p.done);
                    *o = p;
                }
            }
            Event::Finished(id, o) => {
                let Some(i) = self.m.transfers.iter().position(|t| t.job.id == id) else { return };
                if !o.cancelled {
                    let ok = o.errors.is_empty();
                    let title = self.m.t(if ok { "tr.finished" } else { "tr.failed" }).to_owned();
                    let body = self.m.t("tr.done").replace("{}", &o.copied.to_string()).replace("{s}", &o.skipped.to_string());
                    self.own(if ok { "check" } else { "triangle-alert" }, title, body, Some(WidgetId::Transfers), false);
                }
                if self.m.transfers[i].job.op == Op::Move {
                    self.probe_shelf();
                }
                self.m.transfers[i].state = JobState::Done(o);
                self.save("transfers");
            }
            Event::Downloads(d) => {
                for n in &d {
                    let was = self.m.downloads.iter().find(|o| o.id == n.id).map(|o| o.state);
                    if n.state == DlState::Done && was.is_some_and(|w| w != DlState::Done) {
                        let t = self.m.t("dl.done").to_owned();
                        self.own("download", t, n.name.clone(), Some(WidgetId::Transfers), false);
                    }
                }
                self.m.downloads = d;
            }
            Event::DownloadError(u) => {
                let t = self.m.t(if u.is_empty() { "dl.service" } else { "dl.refused" }).to_owned();
                self.m.forms.error = Some(("dl", t));
                if u.is_empty() {
                    self.dl = None;
                } else {
                    self.m.forms.url = u;
                }
            }
            Event::TaskStarted(t) => self.m.tasks.push(t),
            Event::TaskEnded(id, code) => {
                if let Some(i) = self.m.tasks.iter().position(|t| t.id == id) {
                    let t = self.m.tasks.remove(i);
                    let d = f::duration((unix() - t.started) / 1000, self.m.lang);
                    let (icon, k) = if code == Some(0) { ("check", "task.done") } else { ("triangle-alert", "task.failed") };
                    let s = self.m.t(k).replace("{}", &t.name);
                    self.own(icon, s, d, None, false);
                }
            }
            Event::Shelf(v) => v.into_iter().for_each(|(p, i)| self.m.shelf.learn(&p, i)),
            Event::Update(a) => self.updated(a),
            Event::LaunchFailed(n) => {
                let s = self.m.t("launch.failed").replace("{}", &n);
                self.own("triangle-alert", s, String::new(), None, true);
            }
        }
    }

    fn toasts(&mut self, a: Access, list: Vec<Toast>) {
        self.m.access = a;
        // Switched on, but Windows was never asked or its question was closed.
        if a == Access::Unknown && !std::mem::replace(&mut self.notif_asked, true) {
            let (t, d) = (self.m.t("nt.ask").into(), self.m.t("nt.ask.go").into());
            self.own("bell", t, d, Some(WidgetId::Notifications), false);
        }
        // Where notification access is off for the whole computer, Windows refuses without asking.
        if a == Access::Denied && std::mem::take(&mut self.notif_wanted) {
            let (t, d) = (self.m.t("nt.denied").into(), self.m.t("nt.denied.go").into());
            self.own("bell-off", t, d, Some(WidgetId::Notifications), false);
        }
        if a == Access::Allowed {
            self.notif_wanted = false;
            if let Some(seen) = &self.seen_toasts {
                let new: Vec<Toast> = list.iter().filter(|t| !seen.contains(&t.id) && !self.m.s.notify_blocked.contains(&t.app)).take(5).cloned().collect();
                // Where the hub could hold Windows back but did not, Windows already plays a sound.
                // The packaged version never can, so there the choice of sound decides.
                let heard = (win::packaged() || quiet::state() == quiet::State::Held) && new.iter().any(|t| !self.m.s.dnd || self.m.s.notify_priority.contains(&t.app));
                if heard {
                    sound::play(self.m.s.sound, self.m.s.sound_volume);
                }
                for t in new.into_iter().rev() {
                    let hide = self.m.s.hide_sensitive;
                    self.notify(Notice {
                        icon: "bell",
                        image: t.icon.clone(),
                        title: if hide { self.m.t("nt.new").into() } else { t.title },
                        body: if hide { String::new() } else { t.body },
                        open: Some(WidgetId::Notifications),
                        important: self.m.s.notify_priority.contains(&t.app),
                        source: t.app,
                        toast: Some(t.id),
                        update: false,
                    });
                }
            }
            self.seen_toasts = Some(list.iter().map(|t| t.id).collect());
        }
        self.m.toasts = list;
        // The list changed, perhaps by an app Windows had not listed before.
        self.quiet = None;
        self.hub.dirty = true;
    }

    fn battery(&mut self) {
        let old = self.m.battery;
        self.m.battery = system::battery();
        let Some(b) = self.m.battery else { return self.redraw() };
        if old.is_some_and(|o| o.plugged != b.plugged) {
            self.flash("power", WidgetId::Battery);
        }
        let low = !b.plugged && b.level * 100.0 <= self.m.s.low_battery as f32;
        if low && !self.low_warned && self.m.s.on(WidgetId::Battery) {
            let (t, d) = (self.m.t("battery.low").to_owned(), f::percent(b.level, self.m.lang));
            self.own("battery-low", t, d, None, true);
        }
        self.low_warned = low;
        self.redraw();
    }

    fn clipboard(&mut self) {
        if self.clip_on && !self.m.s.private_mode {
            clip::capture_later(self.bus.clone(), self.hub.hwnd.0 as isize, self.m.s.clip_images, self.m.s.clip_excluded.clone());
        }
    }

    fn captured(&mut self, c: clip::Captured) {
        // Consent may have been withdrawn while it was being read.
        if !self.clip_on || self.m.s.private_mode {
            return;
        }
        if let Added::New(id) = self.m.clips.add(c.content, c.app, unix()) {
            if let Some((dib, thumb)) = c.image {
                self.m.thumbs.insert(id, Some(thumb));
                clip::save_image(id, dib);
            }
        }
        self.prune_clips();
        clip::save(&self.m.clips);
    }

    fn prune_clips(&mut self) {
        let l = Limits { count: self.m.s.clip_limit as usize, max_age_ms: self.m.s.clip_days as u64 * 86_400_000 };
        let gone = self.m.clips.prune(l, unix());
        if !gone.is_empty() {
            for id in gone {
                clip::delete_image(id);
                self.m.thumbs.remove(&id);
            }
            clip::save_after_delete(&self.m.clips);
        }
    }

    fn dropped(&mut self, e: DropEvent) {
        self.m.hub.dragging = matches!(e, DropEvent::Enter) && self.m.s.on(WidgetId::Shelf);
        if let DropEvent::Files(p) = e {
            if self.m.s.on(WidgetId::Shelf) && self.m.shelf.add(p) > 0 {
                self.save("shelf");
                self.sync();
                self.open_quietly(WidgetId::Shelf);
                self.unasked = true;
                self.collapse_at = Some(now() + 8000);
            }
        }
        self.redraw();
    }

    /// Looks for the files on the shelf without waiting for slow or absent drives.
    fn probe_shelf(&self) {
        let paths: Vec<String> = self.m.shelf.items.iter().map(|i| i.path.clone()).collect();
        if !paths.is_empty() {
            let bus = self.bus.clone();
            spawn("shelf", move || bus.send(Event::Shelf(paths.into_iter().map(|p| { let i = hub_core::shelf::probe(&p); (p, i) }).collect())));
        }
    }

    // ----- opening and closing -----

    fn open_default(&mut self) {
        let tabs = self.m.tabs();
        let shown = self.m.acts.primary().map(|a| a.widget).filter(|w| tabs.contains(w));
        let w = self.m.glance_tab().or(shown).or(self.m.kept_tab()).or(tabs.first().copied());
        match w {
            Some(w) => self.open(w),
            None => self.open_settings(Some(3), false),
        }
    }

    fn open(&mut self, w: WidgetId) {
        if !w.descriptor().has_panel || !self.m.s.on(w) {
            return self.open_default_if_other(w);
        }
        self.open_quietly(w);
        self.unasked = false;
        if self.m.s.last_tab != Some(w) {
            self.m.s.last_tab = Some(w);
            self.save_at = Some(now() + 500);
        }
        unsafe {
            let h = self.hub.hwnd;
            let fg = GetForegroundWindow();
            if fg != h {
                self.back_to = Some(fg);
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
            self.later.push_back(Box::new(move || {
                let _ = ShowWindow(h, SW_SHOWNA);
                let _ = SetForegroundWindow(h);
                let _ = SetFocus(Some(h));
            }));
        }
        match w {
            WidgetId::Launcher => self.hub.ui.set_focus(id("ls", 0)),
            WidgetId::Clipboard => self.hub.ui.set_focus(id("cs", 0)),
            _ => {}
        }
    }
    fn open_default_if_other(&mut self, w: WidgetId) {
        if self.m.tabs().iter().any(|t| *t != w && self.m.s.on(*t)) {
            let t = self.m.tabs()[0];
            self.open(t);
        }
    }

    /// Shows a panel without taking the keyboard from the current program.
    fn open_quietly(&mut self, w: WidgetId) {
        if self.m.hub.panel() != Some(w) {
            self.hub.ui.reset_view();
            self.m.forms.confirm = None;
            self.m.forms.error = None;
        }
        if self.hidden {
            self.hidden = false;
            self.m.hub.hidden = !self.m.s.enabled;
        }
        self.m.hub.input(Input::OpenPanel(w));
        match w {
            WidgetId::Quick => {
                let _ = self.sys.try_send(system::Msg::Power);
            }
            WidgetId::Shelf => self.probe_shelf(),
            WidgetId::Clipboard => {
                let ids: Vec<u64> = self.m.clips.items.iter().filter(|e| matches!(e.content, Content::Image { .. }) && !self.m.thumbs.contains_key(&e.id)).map(|e| e.id).collect();
                if !ids.is_empty() {
                    let bus = self.bus.clone();
                    spawn("clipboard", move || ids.into_iter().for_each(|i| bus.send(Event::Icon(format!("clip:{i}"), clip::thumbnail(i)))));
                }
            }
            _ => {}
        }
        self.collapse_at = None;
        self.hub.dirty = true;
    }

    fn close_panel(&mut self) {
        self.m.hub.input(Input::CloseAll);
        self.unasked = false;
        self.m.forms.confirm = None;
        self.m.found = None;
        self.m.forms.clip.clear();
        self.m.forms.app.clear();
        // The program list is only needed while the launcher is in use.
        self.m.apps = None;
        self.hub.dirty = true;
        unsafe {
            let h = self.hub.hwnd;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
            let back = self.back_to.take();
            self.later.push_back(Box::new(move || {
                if GetForegroundWindow() == h {
                    if let Some(b) = back.filter(|b| IsWindow(Some(*b)).as_bool()) {
                        let _ = SetForegroundWindow(b);
                    }
                }
            }));
        }
    }

    fn main_click(&mut self) {
        if let Some(w) = self.m.glance_tab() {
            self.open(w);
            self.hub.dirty = true;
            return;
        }
        let acts = !self.m.acts.is_empty();
        if self.m.s.click == ClickAction::Expand && acts && self.m.hub.state() != HubState::Expanded {
            self.m.hub.input(Input::Expand);
            self.collapse_at = None;
        } else {
            self.open_default();
        }
        self.hub.dirty = true;
    }

    fn open_settings(&mut self, page: Option<usize>, intro: bool) {
        if let Some(s) = &mut self.set {
            if let Some(p) = page {
                s.st.page = p;
            }
            s.dirty = true;
            let h = s.hwnd;
            self.later.push_back(Box::new(move || unsafe {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
            }));
            return;
        }
        let Some(mon) = self.monitor() else { return };
        let k = mon.dpi as f32 / 96.0;
        let mut rc = RECT { left: 0, top: 0, right: (settings::SIZE.0 * k) as i32, bottom: (settings::SIZE.1 * k) as i32 };
        let style = if intro { WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU } else { WS_OVERLAPPEDWINDOW };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut rc, style, false, Default::default(), mon.dpi);
            let (w, h) = ((rc.right - rc.left).min(mon.work.w), (rc.bottom - rc.top).min(mon.work.h));
            let (x, y) = (mon.work.x + (mon.work.w - w) / 2, mon.work.y + (mon.work.h - h) / 2);
            // Created without the borrow: creation sends messages to the procedure.
            self.later.push_back(Box::new(move || {
                let Some(hwnd) = CreateWindowExW(Default::default(), SETTINGS_CLASS, w!(""), style, x, y, w, h, None, None, Some(hinst()), None).report("settings", "window") else { return };
                uia::attach(hwnd, brand::PRODUCT);
                with(|a| {
                    if let Some(surf) = Surface::new(&a.g, w.max(16), h.max(16)).report("settings", "surface") {
                        a.set = Some(SettingsWin {
                            hwnd,
                            surf,
                            ui: Default::default(),
                            st: settings::State { page: page.unwrap_or(0), intro: intro.then_some(0) },
                            dirty: true,
                            last: None,
                            scale: k,
                        });
                        a.retheme();
                    }
                });
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }));
        }
    }

    // ----- commands from the interface -----

    fn run_cmds(&mut self) {
        while !self.m.cmds.is_empty() {
            for c in std::mem::take(&mut self.m.cmds) {
                self.exec(c);
            }
        }
    }

    /// Runs a modal dialog without the borrow and hands over the picked paths.
    fn pick(&mut self, title: &'static str, p: Pick<'static>, then: impl FnOnce(&mut App, Vec<PathBuf>) + 'static) {
        self.modal = true;
        let owner = self.set.as_ref().filter(|_| self.m.hub.panel().is_none()).map_or(self.hub.hwnd, |s| s.hwnd);
        self.later.push_back(Box::new(move || {
            let v = shell::pick(owner, title, p);
            with(|a| {
                a.modal = false;
                if !v.is_empty() {
                    then(a, v);
                }
                a.redraw();
            });
        }));
    }

    fn exec(&mut self, c: Cmd) {
        let text = |p: &PathBuf| p.to_string_lossy().into_owned();
        match c {
            Cmd::Media(c) => {
                if let Some(t) = &self.media {
                    let _ = t.try_send(c);
                }
            }
            Cmd::Audio(c) => {
                if let Some(a) = &self.audio {
                    a.send(c);
                }
            }
            Cmd::Brightness(v) => drop_send(&self.sys, system::Msg::Brightness(v)),
            Cmd::Scheme(g) => drop_send(&self.sys, system::Msg::Scheme(g)),
            Cmd::Open(w) => self.open(w),
            Cmd::Close => self.close_panel(),
            Cmd::Settings(Some(usize::MAX)) => {
                if let Some(s) = &self.set {
                    let h = s.hwnd;
                    self.later.push_back(Box::new(move || unsafe {
                        let _ = DestroyWindow(h);
                    }));
                }
            }
            Cmd::Settings(p) => {
                self.close_panel();
                self.open_settings(p, false);
            }
            Cmd::Apply => self.apply(true),
            Cmd::SaveTimers => {
                self.save("timers");
                self.sync();
            }
            Cmd::SaveShelf => {
                self.save("shelf");
                self.sync();
            }
            Cmd::SaveClips => clip::save(&self.m.clips),
            Cmd::SaveReminders => self.save("reminders"),
            Cmd::ClipCopy(id) => {
                let Some(e) = self.m.clips.items.iter().find(|e| e.id == id) else { return };
                if clip::write(self.hub.hwnd, &e.content, id) {
                    let c = e.content.clone();
                    self.m.clips.add(c, None, unix());
                    clip::save(&self.m.clips);
                    self.close_panel();
                } else {
                    let t = self.m.t("clip.failed").to_owned();
                    self.own("triangle-alert", t, String::new(), None, true);
                }
            }
            Cmd::ClipDelete(id) => {
                self.m.clips.remove(id);
                self.m.thumbs.remove(&id);
                clip::delete_image(id);
                clip::save_after_delete(&self.m.clips);
            }
            Cmd::ClipClear => {
                clip::wipe();
                self.m.clips = Default::default();
                self.m.thumbs.clear();
            }
            Cmd::ShelfOpen(p) => {
                let n = hub_core::shelf::file_name(&p);
                shell::launch(&self.bus, p, String::new(), false, n);
            }
            Cmd::ShelfReveal(p) => shell::reveal(p),
            Cmd::ShelfCopyPaths => {
                let t = self.m.shelf.items.iter().map(|i| i.path.as_str()).collect::<Vec<_>>().join("\r\n");
                clip::write(self.hub.hwnd, &Content::Text(t), 0);
            }
            Cmd::ShelfDrag(p) => {
                self.hub.ui.cancel_press();
                self.modal = true;
                self.later.push_back(Box::new(move || {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    drop::drag_out(&p);
                    with(|a| {
                        a.modal = false;
                        a.probe_shelf();
                        a.redraw();
                    });
                }));
            }
            Cmd::ShelfAdd => {
                let t = self.m.t("shelf.add");
                self.pick(t, Pick::Files, move |a, v| {
                    a.m.shelf.add(v.iter().map(text));
                    a.exec(Cmd::SaveShelf);
                });
            }
            Cmd::ShelfTransfer(op) => {
                let sources: Vec<PathBuf> = self.m.shelf.present().into_iter().map(PathBuf::from).collect();
                let t = self.m.t(if op == Op::Copy { "shelf.copyto" } else { "shelf.moveto" });
                self.pick(t, Pick::Folder, move |a, v| {
                    let Some(dest) = v.into_iter().next() else { return };
                    let job = Job { id: a.next_job, op, sources, dest };
                    a.next_job += 1;
                    a.m.transfers.insert(0, Transfer { job: job.clone(), state: JobState::Planning, cancel: Default::default() });
                    a.save("transfers");
                    jobs::plan(&a.bus, job);
                    a.open(WidgetId::Transfers);
                });
            }
            Cmd::JobRun(id, on) => self.job_run(id, on),
            Cmd::JobCancel(id) => {
                if let Some(t) = self.m.transfers.iter().find(|t| t.job.id == id) {
                    t.cancel.store(true, Ordering::Relaxed);
                }
            }
            Cmd::JobRemove(id) => {
                self.m.transfers.retain(|t| t.job.id != id);
                self.save("transfers");
            }
            Cmd::JobResume(id) => {
                if let Some(t) = self.m.transfers.iter_mut().find(|t| t.job.id == id) {
                    t.state = JobState::Planning;
                    self.resuming.push(id);
                    jobs::plan(&self.bus, t.job.clone());
                }
            }
            Cmd::Download(c) => {
                let tx = self.dl.get_or_insert_with(|| jobs::start_downloads(self.bus.clone()));
                let _ = tx.try_send(c);
            }
            Cmd::ToastDismiss(id) => {
                self.m.toasts.retain(|t| t.id != id);
                self.tell(notif::Msg::Dismiss(id));
            }
            Cmd::ToastClear => {
                self.m.toasts.clear();
                self.tell(notif::Msg::Clear);
            }
            Cmd::ToastAccess => {
                self.notif_asked = true;
                self.notif_wanted = true;
                if self.notif.is_none() {
                    self.apply(true);
                }
                if let Some(n) = self.notif.clone() {
                    // The prompt may pump messages: ask without the borrow.
                    self.later.push_back(Box::new(move || notif::ask(&n)));
                }
            }
            Cmd::Launch(t, a, track, n) => shell::launch(&self.bus, t, a, track, n),
            Cmd::LaunchApp(id) => {
                let n = shell::app_display_name(&id);
                shell::launch(&self.bus, format!("{}{id}", shell::APP_PREFIX), String::new(), false, n);
            }
            Cmd::WantIcon(k) => {
                let _ = self.shell.try_send(shell::Want::Icon(k));
            }
            Cmd::WantApps => {
                if !self.wants_apps {
                    self.wants_apps = self.shell.try_send(shell::Want::Apps).is_ok();
                }
            }
            Cmd::Autostart(v) => {
                if !set_autostart(v) {
                    log("app", "startup entry could not be changed");
                }
                self.m.autostart = autostart();
            }
            Cmd::Export => {
                let t = self.m.t("adv.export");
                self.pick(t, Pick::SaveJson("dynamic-hub-settings.json"), |a, v| {
                    if store::save(&v[0], &a.m.s).is_err() {
                        a.m.forms.error = Some(("import", a.m.t("adv.export.failed").into()));
                    }
                });
            }
            Cmd::Import => {
                let t = self.m.t("adv.import");
                self.pick(t, Pick::OpenJson, |a, v| {
                    let ok = std::fs::metadata(&v[0]).is_ok_and(|m| m.len() < 1 << 20);
                    match std::fs::read(&v[0]).ok().filter(|_| ok).and_then(|b| Settings::from_json(&b)) {
                        Some(s) => {
                            a.m.s = Settings { onboarded: true, ..s };
                            a.m.forms.error = None;
                            a.apply(true);
                        }
                        None => a.m.forms.error = Some(("import", a.m.t("adv.import.failed").into())),
                    }
                });
            }
            Cmd::PickShortcut(folder) => {
                let t = self.m.t(if folder { "set.pick_folder" } else { "set.pick_app" });
                self.pick(t, if folder { Pick::Folder } else { Pick::File }, move |a, v| {
                    let p = &v[0];
                    let exe = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
                    let name = if exe { shell::describe(p) } else { p.file_stem().or(p.file_name()).map_or_else(|| text(p), |n| n.to_string_lossy().into_owned()) };
                    a.m.s.shortcuts.push(Shortcut { name, target: text(p), args: String::new(), track: false });
                    a.apply(true);
                });
            }
            Cmd::UpdateLook => self.look_for_update(true),
            Cmd::UpdateLater => {
                self.m.s.update_after = unix() + 3 * update::DAY_MS;
                self.save("settings");
            }
            Cmd::UpdateInstall => {
                if self.m.update.installing() {
                    return;
                }
                self.offer = false;
                self.m.notices.retain(|n| !n.update);
                self.m.update = update::State::Installing(0.0);
                // What is not saved yet must not wait for Windows to close the program.
                self.save("settings");
                match self.found.clone() {
                    Some(f) => {
                        let owner = self.set.as_ref().map_or(self.hub.hwnd, |s| s.hwnd);
                        let bus = self.bus.clone();
                        self.activatable(true);
                        self.later.push_back(Box::new(move || {
                            let _ = unsafe { SetForegroundWindow(owner) };
                            if !update::install(&bus, owner, &f) {
                                with(|a| a.updated(update::Answer::Failed));
                            }
                        }));
                    }
                    None => self.updated(update::Answer::Failed),
                }
            }
            Cmd::OpenLogs => {
                log("app", "log folder opened");
                let p = file("diagnostics.log").to_string_lossy().into_owned();
                shell::reveal(p);
            }
            Cmd::ClearData => {
                clip::wipe();
                self.m.clips = Default::default();
                self.m.thumbs.clear();
                self.m.timers = Default::default();
                self.m.reminders = Default::default();
                self.m.shelf.clear();
                self.m.transfers.retain(|t| matches!(t.state, JobState::Running(..)));
                for n in ["timers.json", "reminders.json", "shelf.json", "transfers.json", "diagnostics.log", "diagnostics.old.log"] {
                    disk::later(move || store::remove(&file(n)));
                }
                self.sync();
            }
            Cmd::ResetSettings => {
                self.m.s = Settings { onboarded: true, ..Default::default() };
                self.apply(true);
            }
            Cmd::Quit => {
                self.shutdown();
                unsafe { PostQuitMessage(0) };
            }
        }
        self.redraw();
    }

    fn tell(&self, m: notif::Msg) {
        if let Some(n) = &self.notif {
            let _ = n.try_send(m);
        }
    }

    fn job_run(&mut self, id: u32, on: Collision) {
        let Some(t) = self.m.transfers.iter_mut().find(|t| t.job.id == id) else { return };
        let JobState::Asking(p) = std::mem::replace(&mut t.state, JobState::Running(Default::default(), Rate::default())) else { return };
        t.cancel = Arc::new(AtomicBool::new(false));
        jobs::run(&self.bus, t.job.clone(), p, on, t.cancel.clone());
        self.sync();
    }

    fn shutdown(&mut self) {
        quiet::release();
        sound::stop();
        for t in &self.m.transfers {
            t.cancel.store(true, Ordering::Relaxed);
        }
        if self.save_at.is_some() {
            self.save("settings");
        }
        disk::flush();
        if self.tray {
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.tray_data()) };
            self.tray = false;
        }
        log("app", "closed");
    }

    // ----- hub window messages -----

    fn hub_msg(&mut self, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        let taskbar = *TASKBAR.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        let done = Some(LRESULT(0));
        match msg {
            WM_BUS => self.drain(),
            WM_TIMER => match w.0 {
                T_WAKE => {
                    unsafe {
                        let _ = KillTimer(Some(h), T_WAKE);
                    }
                    self.due();
                }
                T_FULL => {
                    unsafe {
                        let _ = KillTimer(Some(h), T_FULL);
                    }
                    MOVE_PENDING.store(false, Ordering::Relaxed);
                    self.fullscreen();
                }
                T_CONFINED => {
                    if !pointer_confined() {
                        let _ = unsafe { KillTimer(Some(h), T_CONFINED) };
                        self.fullscreen();
                    }
                }
                T_FRAME => unsafe {
                    let _ = KillTimer(Some(h), T_FRAME);
                },
                _ => {
                    unsafe {
                        let _ = KillTimer(Some(h), T_PLACE);
                    }
                    self.fullscreen();
                    self.redraw();
                }
            },
            WM_FULLSCREEN => unsafe {
                // Let the window finish moving, then look once.
                SetTimer(Some(h), T_FULL, if w.0 == 1 { 250 } else { 60 }, None);
            },
            WM_HOTKEY => match w.0 {
                1 if self.m.hub.panel().is_some() && self.hub.shown => self.close_panel(),
                1 => self.open_default(),
                2 => self.open(WidgetId::Clipboard),
                _ => self.toggle_hidden(),
            },
            WM_SHOW => {
                if w.0 == 1 || !self.m.s.enabled || self.set.is_some() {
                    self.open_settings(None, false);
                } else {
                    self.open_default();
                }
            }
            WM_TRAY => match (l.0 & 0xFFFF) as u32 {
                WM_CONTEXTMENU => self.tray_menu(),
                TRAY_SELECT | TRAY_KEYSELECT => self.open_default(),
                _ => {}
            },
            WM_CLIPBOARDUPDATE => self.clipboard(),
            WM_POWERBROADCAST => {
                match w.0 as u32 {
                    PBT_APMPOWERSTATUSCHANGE | PBT_POWERSETTINGCHANGE => self.battery(),
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                        self.battery();
                        self.due();
                        if let Some(m) = &self.media {
                            let _ = m.try_send(MediaCmd::Refresh);
                        }
                        unsafe { SetTimer(Some(h), T_PLACE, 1500, None) };
                    }
                    _ => {}
                }
                return Some(LRESULT(1));
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                self.retheme();
                self.apply_tray();
            }
            WM_TIMECHANGE => self.due(),
            WM_DISPLAYCHANGE | WM_DPICHANGED => unsafe {
                // Displays settle over several messages.
                SetTimer(Some(h), T_PLACE, 300, None);
                self.redraw();
            },
            WM_CLOSE => self.exec(Cmd::Quit),
            WM_ENDSESSION if w.0 != 0 => self.shutdown(),
            WM_ACTIVATE => {
                if w.0 & 0xFFFF == 0 && !self.modal && self.m.s.outside_click && self.m.hub.panel().is_some() {
                    self.back_to = None;
                    self.close_panel();
                }
            }
            WM_MOUSEACTIVATE if self.m.hub.panel().is_none() => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_SETCURSOR => return None,
            _ if msg == taskbar => {
                self.tray = false;
                self.apply_tray();
            }
            WM_MOUSEMOVE if self.hub.drag.is_some() => {
                if w.0 & MK_LBUTTON.0 as usize == 0 {
                    // The release went to somebody else.
                    self.drop_hub();
                }
                self.hub.dirty = true;
            }
            WM_LBUTTONUP if self.hub.drag.is_some() => {
                self.drop_hub();
                let _ = unsafe { ReleaseCapture() };
            }
            WM_CAPTURECHANGED if self.hub.drag.is_some() && l.0 != h.0 as isize => self.drop_hub(),
            // A game can take the pointer long after it came to the front.
            WM_MOUSEMOVE if self.hub.ui.mouse.is_none() && self.m.hub.panel().is_none() && self.m.s.through == Through::Games && pointer_confined() => {
                self.hub.through = true;
                self.pass_mouse();
                unsafe { SetTimer(Some(h), T_CONFINED, 1000, None) };
            }
            WM_MOUSEMOVE => {
                let first = self.hub.ui.mouse.is_none();
                self.input(false, h, msg, w, l);
                if w.0 & MK_LBUTTON.0 as usize != 0 && self.hub.ui.dragged.is_some_and(|d| ["idle", "main", "other", "expanded"].iter().any(|k| d == id(k, 0)) || self.m.hub.panel().is_none() && self.hub.ui.node(d).is_some_and(|n| !n.rect.has(self.hub.body.cx(), self.hub.body.cy()) && self.m.s.look == Look::Bubbles)) {
                    self.grab_hub();
                }
                if first {
                    self.collapse_at = None;
                    if self.m.s.hover_expand && matches!(self.hub.state, HubState::Compact | HubState::Multiple) {
                        self.hover_at = Some(now() + self.m.s.hover_delay as u64);
                    }
                    self.schedule();
                }
            }
            WM_MOUSELEAVE => {
                self.hub.ui.mouse_leave();
                self.hover_at = None;
                if self.hub.state == HubState::Expanded {
                    self.collapse_at = Some(now() + 700);
                } else if self.unasked {
                    self.collapse_at = Some(now() + 4000);
                }
                self.hub.dirty = true;
            }
            WM_LBUTTONDOWN if self.unasked => {
                // Now it is wanted: take the keyboard, so a click elsewhere closes it as usual.
                if let Some(p) = self.m.hub.panel() {
                    self.open(p);
                }
                self.input(false, h, msg, w, l);
            }
            WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => {
                self.m.hub.input(Input::Back);
                self.close_panel();
            }
            _ => return if self.input(false, h, msg, w, l) { done } else { None },
        }
        done
    }

    /// Mouse and keyboard, shared by both windows. Returns whether it was handled.
    fn input(&mut self, set: bool, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        let ms = self.motion().content();
        let k = if set { self.set.as_ref().map_or(1.0, |s| s.scale) } else { self.hub.scale };
        let (ui, dirty) = match (set, &mut self.set) {
            (true, Some(s)) => (&mut s.ui, &mut s.dirty),
            (true, None) => return false,
            _ => (&mut self.hub.ui, &mut self.hub.dirty),
        };
        let p = xy(l);
        let (x, y) = (p.0 / k, p.1 / k);
        match msg {
            WM_MOUSEMOVE => {
                if ui.mouse.is_none() {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut t) };
                    *dirty = true;
                }
                *dirty |= ui.mouse_move(x, y, now());
            }
            WM_MOUSELEAVE => {
                ui.mouse_leave();
                *dirty = true;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                ui.mouse_down(x, y);
                unsafe { SetCapture(h) };
                *dirty = true;
            }
            WM_LBUTTONUP => {
                ui.mouse_up(x, y);
                let _ = unsafe { ReleaseCapture() };
                *dirty = true;
            }
            // After an ordinary release nothing is pressed any more; otherwise the press was taken away.
            WM_CAPTURECHANGED => {
                ui.cancel_press();
                *dirty = true;
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT { x: p.0 as i32, y: p.1 as i32 };
                let _ = unsafe { ScreenToClient(h, &mut pt) };
                let n = (w.0 >> 16 & 0xFFFF) as i16 as f32 / 120.0;
                *dirty |= ui.wheel(pt.x as f32 / k, pt.y as f32 / k, n, ms);
            }
            WM_CHAR => {
                let c = w.0 as u16;
                let s = match (c, self.high_surrogate.take()) {
                    (0xD800..=0xDBFF, _) => {
                        self.high_surrogate = Some(c);
                        return true;
                    }
                    (0xDC00..=0xDFFF, Some(hi)) => char::decode_utf16([hi, c]).next().and_then(|r| r.ok()),
                    _ => char::from_u32(c as u32),
                };
                if let Some(c) = s.filter(|c| !c.is_control()) {
                    ui.key(Key::Char(c));
                    *dirty = true;
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = VIRTUAL_KEY(w.0 as u16);
                let ctrl = held(VK_CONTROL);
                if set && self.m.forms.capture.is_some() {
                    if vk == VK_ESCAPE {
                        self.m.forms.capture = None;
                    } else {
                        let c = Hotkey { ctrl, alt: held(VK_MENU), shift: held(VK_SHIFT), win: held(VK_LWIN) || held(VK_RWIN), vk: vk.0 };
                        settings::captured(&mut self.m, c);
                        self.run_cmds();
                    }
                    self.redraw();
                    return true;
                }
                if msg == WM_SYSKEYDOWN {
                    return false;
                }
                let edit = ui.focused_role() == Some(Role::Edit);
                *dirty = true;
                // Typing takes over from the pointer until it moves again.
                ui.mouse_leave();
                match vk {
                    VK_TAB if ctrl => {
                        let back = held(VK_SHIFT);
                        self.next_tab(set, back);
                    }
                    VK_TAB => ui.move_focus(held(VK_SHIFT)),
                    VK_RETURN => ui.key(Key::Enter),
                    VK_LEFT => ui.key(Key::Left),
                    VK_RIGHT => ui.key(Key::Right),
                    VK_UP => ui.key(Key::Up),
                    VK_DOWN if edit => ui.move_focus(false),
                    VK_DOWN => ui.key(Key::Down),
                    VK_HOME => ui.key(Key::Home),
                    VK_END => ui.key(Key::End),
                    VK_BACK if edit => ui.key(if ctrl { Key::WordBack } else { Key::Back }),
                    VK_DELETE if edit => ui.key(Key::Delete),
                    VK_V if ctrl && edit => ui.paste = clip::read_text(h),
                    VK_A if ctrl && edit => ui.select_all(),
                    _ => return false,
                }
            }
            WM_UIA_CLICK => {
                ui.click(w.0 as Id);
                *dirty = true;
            }
            WM_UIA_VALUE => {
                ui.set_value(w.0 as Id, f32::from_bits(l.0 as u32));
                *dirty = true;
            }
            WM_UIA_FOCUS => {
                ui.set_focus(w.0 as Id);
                ui.focus_ring = true;
                *dirty = true;
            }
            _ => return false,
        }
        true
    }

    fn next_tab(&mut self, set: bool, back: bool) {
        let step = |i: usize, n: usize| if back { (i + n - 1) % n } else { (i + 1) % n };
        if set {
            if let Some(s) = self.set.as_mut().filter(|s| s.st.intro.is_none()) {
                s.st.page = step(s.st.page, 8);
            }
        } else if let Some(p) = self.m.hub.panel() {
            let t = self.m.tabs();
            if let Some(i) = t.iter().position(|x| *x == p) {
                self.open(t[step(i, t.len())]);
            }
        }
    }

    fn settings_msg(&mut self, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let s = self.set.as_mut()?;
        match msg {
            WM_PAINT => {
                s.dirty = true;
                self.draw_settings();
                unsafe {
                    let _ = ValidateRect(Some(h), None);
                }
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_SIZE => s.dirty = true,
            WM_GETMINMAXINFO => unsafe {
                let m = &mut *(l.0 as *mut MINMAXINFO);
                m.ptMinTrackSize = POINT { x: (settings::MIN.0 * s.scale) as i32, y: (settings::MIN.1 * s.scale) as i32 };
            },
            WM_DPICHANGED => {
                s.scale = (w.0 & 0xFFFF) as f32 / 96.0;
                s.dirty = true;
                let q = unsafe { *(l.0 as *const RECT) };
                self.later.push_back(Box::new(move || unsafe {
                    let _ = SetWindowPos(h, None, q.left, q.top, q.right - q.left, q.bottom - q.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }));
            }
            WM_DESTROY => {
                // Closing the introduction early keeps the safe defaults.
                if s.st.intro.is_some() {
                    self.m.s.onboarded = true;
                    self.save_at = Some(now());
                }
                self.m.forms.capture = None;
                self.m.forms.confirm = None;
                self.set = None;
                self.later.push_back(Box::new(move || uia::detach(h)));
                self.schedule();
            }
            WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 && self.m.forms.capture.is_none() => self.exec(Cmd::Settings(Some(usize::MAX))),
            _ => return if self.input(true, h, msg, w, l) { Some(LRESULT(0)) } else { None },
        }
        Some(LRESULT(0))
    }

    // ----- placement -----

    /// The mouse pulls the capsule off its place.
    fn grab_hub(&mut self) {
        let (w, h) = (self.hub.w.value.max(20.0), self.hub.h.value.max(16.0));
        let (x, y) = self.hub.ui.press_at;
        let (x, y) = (x - self.hub.body.x, y - self.hub.body.y);
        // Lying down it turns when its end touches the side; standing it has no such end.
        let reach = |d: f32| if self.m.dock.side() { 90.0 } else { (d + 8.0).clamp(64.0, 180.0) };
        // The top holds on a little, so that a careless move does not tear it off.
        let reach = (reach(x), reach(w - x), y.min(40.0) + 36.0);
        self.hub.ui.cancel_press();
        self.hover_at = None;
        self.collapse_at = None;
        if self.hub.state == HubState::Expanded {
            self.m.hub.input(Input::CloseAll);
        }
        self.hub.drag = Some(Drag { hold: ((x / w).clamp(-1.0, 2.0), (y / h).clamp(-1.0, 2.0)), reach, dock: self.m.dock, at: POINT::default() });
        unsafe {
            if let Ok(c) = LoadCursorW(None, IDC_SIZEALL) {
                SetCursor(Some(c));
            }
        }
        self.hub.dirty = true;
    }

    /// Lets go: the hub stays at the edge it is over, or where it is.
    fn drop_hub(&mut self) {
        let Some(d) = self.hub.drag.take() else { return };
        let here = unsafe { monitor(MonitorFromPoint(d.at, MONITOR_DEFAULTTONEAREST)) };
        if let Some(mon) = here {
            let spot = position::drop_at(&mon, d.dock, self.hub.mid, self.hub.mid_h, &self.m.s.spot());
            if self.monitor().is_some_and(|m| m.name != mon.name) {
                self.m.s.monitor = if mon.primary { MonitorChoice::Primary } else { MonitorChoice::Named(mon.name) };
            }
            self.m.s.set_spot(spot);
            self.save_at = Some(now() + 500);
        }
        self.hub.glide = true;
        self.fullscreen();
        self.redraw();
        self.schedule();
    }

    /// Display and edge under the pointer while the capsule is being dragged.
    fn follow(&mut self) -> Option<position::Monitor> {
        let d = self.hub.drag.as_mut()?;
        let mon = unsafe {
            let _ = GetCursorPos(&mut d.at);
            monitor(MonitorFromPoint(d.at, MONITOR_DEFAULTTONEAREST))
        }?;
        let k = position::scale(mon.dpi, self.m.s.scale);
        let dock = position::edge(&mon, (d.at.x, d.at.y), ((d.reach.0 * k) as i32, (d.reach.1 * k) as i32, (d.reach.2 * k) as i32));
        let turns = dock != d.dock && (dock.side() || d.dock.side());
        d.dock = dock;
        if turns {
            // Its shape changes under the pointer: hold it in the middle from here on.
            d.hold = (0.5, 0.5);
        }
        Some(mon)
    }

    fn monitor(&self) -> Option<position::Monitor> {
        let all = monitors();
        let active = unsafe { monitor(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY)) }.map(|m| m.name);
        position::choose(&all, &self.m.s.monitor, active.as_deref()).cloned()
    }

    fn fullscreen(&mut self) {
        let old = (self.m.hub.fullscreen, self.m.hub.over, self.hub.through);
        let full = self.is_fullscreen();
        let confined = self.m.s.through == Through::Games && pointer_confined();
        if confined {
            unsafe { SetTimer(Some(self.hub.hwnd), T_CONFINED, 1000, None) };
        }
        self.hub.through = match self.m.s.through {
            Through::Games => full || confined || self.game_in_front(),
            Through::Always => true,
            Through::Never => false,
        };
        let presenting = unsafe { SHQueryUserNotificationState() }.is_ok_and(|q| q == QUNS_PRESENTATION_MODE);
        self.m.hub.fullscreen = self.m.s.fullscreen != Fullscreen::Show && full;
        // Never in front of an audience.
        self.m.hub.over = self.m.s.fullscreen == Fullscreen::Notify && !presenting;
        if old != (self.m.hub.fullscreen, self.m.hub.over, self.hub.through) || self.m.s.monitor == MonitorChoice::Active {
            self.hub.dirty = true;
        }
    }

    /// A game on the hub's display, in a window or not.
    fn game_in_front(&self) -> bool {
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_invalid() || !is_game(fg) {
            return false;
        }
        let at = unsafe { monitor(MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY)) };
        matches!((at, self.monitor()), (Some(a), Some(b)) if a.name == b.name)
    }

    /// Lets the mouse through to the program below. An open panel was asked for and takes it.
    fn pass_mouse(&mut self) {
        let want = self.hub.through && self.m.hub.panel().is_none() && self.hub.drag.is_none();
        if want == self.hub.passing {
            return;
        }
        self.hub.passing = want;
        let h = self.hub.hwnd;
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let bit = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(h, GWL_EXSTYLE, if want { ex | bit } else { ex & !bit });
        }
        if want {
            self.hub.ui.cancel_press();
            self.hub.ui.mouse_leave();
            self.hover_at = None;
        }
    }

    fn is_fullscreen(&self) -> bool {
        unsafe {
            if let Ok(q) = SHQueryUserNotificationState() {
                if q == QUNS_RUNNING_D3D_FULL_SCREEN || q == QUNS_PRESENTATION_MODE {
                    return true;
                }
            }
            let fg = GetForegroundWindow();
            if fg.is_invalid() || fg == GetDesktopWindow() || fg == GetShellWindow() || matches!(class_of(fg).as_str(), "WorkerW" | "Progman" | "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "ForegroundStaging") {
                return false;
            }
            let mut q = RECT::default();
            // Maximised windows cover the screen too when the taskbar hides itself.
            if GetWindowRect(fg, &mut q).is_err() || IsZoomed(fg).as_bool() && GetWindowLongPtrW(fg, GWL_STYLE) & WS_CAPTION.0 as isize == WS_CAPTION.0 as isize {
                return false;
            }
            let (Some(at), Some(hub)) = (monitor(MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY)), self.monitor()) else { return false };
            at.name == hub.name && position::covers(rect(q), at.bounds)
        }
    }

    /// Arms the single timer for the next moment anything changes by itself.
    fn schedule(&mut self) {
        let (t, u) = (now(), unix());
        let mut next: Option<u64> = None;
        let mut at = |ms: Option<u64>| next = [next, ms].into_iter().flatten().min();
        at(self.m.acts.next_deadline(t).map(|d| d.saturating_sub(t)));
        at(self.m.timers.next_deadline().map(|d| d.saturating_sub(u)));
        let (dt, sec) = local();
        let minute = 60_000 - sec as u64 * 1000 + 30;
        at(self.m.reminders.next_deadline().map(|d| ((d - dt.minutes()).max(0) as u64 * 60_000).saturating_sub(sec as u64 * 1000) + 30));
        for d in [self.notice_until, self.collapse_at, self.hover_at, self.save_at, self.update_at] {
            at(d.map(|d| d.saturating_sub(t)));
        }
        if self.hub.state.visible() {
            at(panels::tick(&self.m, self.hub.state));
            let clock = matches!(self.hub.state, HubState::Idle | HubState::DoNotDisturb) && self.m.s.idle != IdleContent::Icon
                || matches!(self.hub.state, HubState::Panel(WidgetId::Calendar | WidgetId::Clipboard));
            at(clock.then_some(minute));
        }
        let tips = [matches!(self.hub.state, HubState::Panel(_)).then_some(&self.hub.ui), self.set.as_ref().map(|s| &s.ui)];
        for ui in tips.into_iter().flatten() {
            at(ui.tooltip_due(t).map(|x| x.1).filter(|w| *w > 0));
        }
        unsafe {
            match next {
                Some(ms) => {
                    SetTimer(Some(self.hub.hwnd), T_WAKE, ms.clamp(10, 3_600_000) as u32, None);
                }
                None => {
                    let _ = KillTimer(Some(self.hub.hwnd), T_WAKE);
                }
            }
        }
    }

    // ----- drawing -----

    /// Draws what changed. Returns whether an animation needs another frame.
    fn frame(&mut self) -> bool {
        let mut more = false;
        let mut worked = false;
        if self.hub.dirty {
            worked = true;
            self.hub.dirty = self.draw_hub();
            more |= self.hub.dirty;
        }
        // At rest: forget the clock now, or the next animation would begin by
        // jumping ahead by the time spent idle.
        if let Some(last) = self.hub.last.take_if(|_| !self.hub.dirty) {
            let (n, sum, max) = std::mem::take(&mut self.hub.frames);
            if let Some(first) = self.hub.first.take().filter(|_| self.trace && n > 3) {
                let secs = (last - first).as_secs_f32();
                log("frames", format_args!("{n} frames in {:.0} ms = {:.0} fps, display {} Hz, draw avg {:.2} ms, max {max:.2} ms",
                    secs * 1000.0, (n - 1) as f32 / secs, self.hub.hz, sum / n as f32));
            }
        }
        if self.set.as_ref().is_some_and(|s| s.dirty) {
            worked = true;
            more |= self.draw_settings();
        }
        self.run_cmds();
        if worked {
            self.schedule();
        }
        more || self.hub.dirty || self.set.as_ref().is_some_and(|s| s.dirty)
    }

    fn draw_hub(&mut self) -> bool {
        let click = self.hub.ui.peek_click();
        if matches!(self.hub.state, HubState::Idle | HubState::DoNotDisturb | HubState::Compact | HubState::Multiple) && click.is_some_and(|c| c == id("idle", 0) || c == id("main", 0)) {
            self.main_click();
        }
        self.m.acts.tick(now());
        self.offer_update();
        // Each notice gets its full time, also when the one before was closed early.
        let front = self.m.notices.front().map(|n| (n.title.clone(), n.body.clone()));
        if front != self.reading {
            self.reading = front;
            self.notice_until = None;
        }
        if self.m.notices.is_empty() {
            self.notice_until = None;
        } else if self.notice_until.is_none() {
            self.notice_until = Some(now() + self.reading_ms());
        }
        let kept = self.m.kept_tab();
        self.m.acts.prefer(kept, now());
        self.m.hub.glance = self.m.glance_tab().is_some();
        self.m.hub.activities = self.m.acts.secondary().len() + self.m.acts.primary().is_some() as usize;
        // A notification waits until the capsule is let go.
        self.m.hub.notification = !self.m.notices.is_empty() && self.hub.drag.is_none();
        self.m.hub.settle();
        let held = self.follow();
        let dock = self.hub.drag.as_ref().map_or(self.m.s.dock, |d| d.dock);
        let turned = dock != self.m.dock && (dock.side() || self.m.dock.side());
        self.m.dock = dock;
        if turned {
            self.hub.glide = true;
        }
        let state = self.m.hub.state();
        self.pass_mouse();
        let attached = self.m.s.look.notch() && dock != Dock::Free;
        if (self.hub.ear.target() > 0.5) != attached {
            self.hub.glide = true;
        }
        let motion = self.motion();
        let started = Instant::now();
        let dt = self.hub.last.map_or(0.008, |l| (started - l).as_secs_f32());
        self.hub.last = Some(started);

        // Retarget from wherever the capsule currently is.
        let old = self.hub.state;
        let key = match state {
            HubState::Compact | HubState::Multiple | HubState::Expanded => self.m.acts.primary().map(|a| a.key.clone()).unwrap_or_default(),
            HubState::Notification => self.m.notices.front().map(|n| format!("{}{}", n.title, n.body)).unwrap_or_default(),
            _ => String::new(),
        };
        let moved = state != old;
        if turned && state.visible() {
            self.hub.prev = None;
            self.hub.fade = Spring::new(0.0);
            self.hub.fade.to(1.0, motion.content() * 1.25);
        }
        if moved || key != self.hub.key {
            if moved && !turned && old.visible() && state.visible() {
                self.hub.prev = Some(old);
            }
            if state.visible() {
                self.hub.fade = Spring::new(if old.visible() { 0.0 } else { 1.0 });
                self.hub.fade.to(1.0, motion.content() * 1.25);
            }
            if state == HubState::Notification {
                uia::announce(self.hub.hwnd, &panels::describe(&self.m, state));
            }
            self.hub.state = state;
            self.hub.key = key;
        }
        let g = &self.g;
        let (tw, th) = panels::size(&self.m, state, &|s, f| g.measure(s, f));
        let ms = if state.weight() < old.weight() || tw < self.hub.w.target() && !moved {
            motion.contract()
        } else {
            match state {
                HubState::Panel(_) => motion.panel(),
                HubState::Notification => motion.notify(),
                _ => motion.expand(),
            }
        };
        if self.hub.w.target() != tw {
            self.hub.w.to(tw, ms);
        }
        if self.hub.h.target() != th {
            self.hub.h.to(th, ms);
        }
        let vis = state.visible() as u8 as f32;
        if self.hub.vis.target() != vis {
            self.hub.vis.to(vis, if motion.reduced() { 0.0 } else { motion.content() });
        }

        if turned {
            // The flares belong to the edge it has left.
            self.hub.ear = Spring::new(0.0);
        }
        if self.hub.ear.target() != attached as u8 as f32 {
            self.hub.ear.to(attached as u8 as f32, motion.content());
        }
        let cover = panels::cover(&self.m, state).map(|a| Theme::cover(a.tones()));
        if let Some((_, tones)) = &cover {
            if self.hub.tones[1] != *tones {
                self.hub.tones = [if self.hub.tint.value > 0.01 { self.hub.tones[1] } else { *tones }, *tones];
                self.hub.turn = Spring::new(0.0);
                self.hub.turn.to(1.0, motion.content() * 2.0);
            }
        }
        self.m.tinted = cover.is_some();
        if self.hub.tint.target() != self.m.tinted as u8 as f32 {
            self.hub.tint.to(self.m.tinted as u8 as f32, motion.content());
        }

        // Sampling and level metering run only while their result is on screen.
        let sample = match state {
            HubState::Panel(WidgetId::System) => Some(self.m.s.refresh_ms),
            // The capsule is on screen all day: a calmer rhythm.
            HubState::Idle | HubState::DoNotDisturb if self.m.glance_tab() == Some(WidgetId::System) => Some(self.m.s.refresh_ms.max(3000)),
            s if panels::shows_load(&self.m, s) => Some(self.m.s.refresh_ms.max(3000)),
            _ => None,
        };
        if sample != self.sampling {
            self.m.cpu_hist.clear();
            if sample.is_none() {
                self.m.sample = None;
            }
            self.sampling = sample;
            drop_send(&self.sys, system::Msg::Sample(sample));
        }
        // Hidden or behind a fullscreen app nobody would see them here.
        let shows = state.visible() || state == HubState::Suppressed && self.m.hub.over;
        let quiet = self.m.s.only_hub && self.m.s.on(WidgetId::Notifications) && self.m.access == Access::Allowed && shows;
        if self.quiet != Some(quiet) {
            self.quiet = Some(quiet);
            let bus = self.bus.clone();
            let apps = self.m.toasts.iter().map(|t| t.app_id.clone()).collect();
            quiet::want(quiet, apps, move || bus.send(Event::Quiet));
        }
        let visual = panels::wave_visible(&self.m, state);
        if visual != self.visual {
            self.visual = visual;
            self.m.peaks.clear();
            if let Some(m) = &self.media {
                let _ = m.try_send(MediaCmd::Visualize(visual));
            }
        }

        let hub = &mut self.hub;
        for s in [&mut hub.w, &mut hub.h, &mut hub.vis, &mut hub.fade, &mut hub.ear, &mut hub.tint, &mut hub.turn].into_iter().chain(&mut hub.slip) {
            s.step(dt);
        }
        if hub.vis.value <= 0.001 && vis == 0.0 {
            if hub.shown {
                hub.shown = false;
                unsafe {
                    let _ = ShowWindow(hub.hwnd, SW_HIDE);
                    let _ = ShowWindow(hub.shadow, SW_HIDE);
                }
                uia::update(hub.hwnd, &[], 1.0, None);
            }
            return hub.vis.active();
        }
        let Some(mon) = held.or_else(|| self.monitor()) else { return false };
        if self.hub.first.is_none() {
            self.hub.first = Some(started);
            self.hub.hz = refresh_rate(&mon.name);
        }
        let gap = if attached { 0 } else { self.m.s.offset_y };
        // What lies around the capsule at its final size.
        let goal = r(0.0, 0.0, tw, th);
        let around = |all: &[(panels::Bubble, R)], q: R| {
            let far = |f: fn(&R) -> f32| all.iter().map(|b| f(&b.1)).fold(0.0f32, f32::max);
            (all.iter().map(|b| q.x - b.1.x).fold(0.0f32, f32::max), all.iter().map(|b| q.y - b.1.y).fold(0.0f32, f32::max), (far(R::right) - q.right()).max(0.0), (far(R::bottom) - q.bottom()).max(0.0))
        };
        let extra = around(&panels::bubbles(&self.m, state, goal, false), goal);
        let hub = &mut self.hub;
        let k = position::scale(mon.dpi, self.m.s.scale)
            // Never larger than the display, whatever the scale.
            .min(mon.work.w as f32 / (tw + extra.0 + extra.2 + if dock.side() { gap as f32 } else { 0.0 } + 16.0))
            .min(mon.work.h as f32 / (th + extra.1 + extra.3 + gap as f32 + 16.0));
        hub.scale = k;
        let (w, h) = (hub.w.value.max(20.0), hub.h.value.max(16.0));
        let side = dock.side();
        let spot = position::Spot { dock, gap, ..self.m.s.spot() };
        // Even along the axis it is centred on, so the middle never wavers.
        let ph = if side { (h * k / 2.0).round() as i32 * 2 } else { (h * k).round() as i32 };
        let pw = (w * k / 2.0).round() as i32 * 2;
        let rad = (w.min(h) / 2.0).min(self.m.s.radius);
        let ear = hub.ear.value.clamp(0.0, 1.0);
        // The corners at the edge: from round over square to flared.
        let flare = if ear > 0.0 { ear * (rad + EAR.min(if side { w } else { h } - rad)) - rad } else { -rad };
        let e = flare.max(0.0);
        let free = r(0.0, 0.0, pw as f32 / k, ph as f32 / k);
        let near = around(&panels::bubbles(&self.m, state, free, spot.rises()), free);
        let (ew, eh) = if side { (0.0, e) } else { (e, 0.0) };
        let px = |v: f32| (v * k).ceil() as i32;
        let (ml, mt, mr, mb) = (px(near.0.max(ew)), px(near.1.max(eh)), px(near.2.max(ew)), px(near.3.max(eh)));
        let (fw, fh) = (pw + ml + mr, ph + mt + mb);
        if hub.surf.w < fw || hub.surf.h < fh {
            // Sized for the target, so growing does not reallocate every frame.
            let (nw, nh) = (fw.max((tw * k) as i32 + ml + mr + 8), fh.max((th * k) as i32 + mt + mb + 8));
            match Surface::new(&self.g, nw, nh) {
                Ok(s) => hub.surf = s,
                Err(_) => return false,
            }
        } else if hub.surf.h > fh * 3 && !hub.h.active() && !hub.w.active() && hub.surf.h > (120.0 * k) as i32 {
            // Back to a small capsule: give the panel's memory back.
            if let Ok(s) = Surface::new(&self.g, fw.max((420.0 * k) as i32), fh.max((60.0 * k) as i32)) {
                hub.surf = s;
            }
        }
        let view = r(ml as f32 / k, mt as f32 / k, free.w, free.h);
        let whole = r(0.0, 0.0, fw as f32 / k, fh as f32 / k);
        hub.body = view;
        let bubbles = panels::bubbles(&self.m, state, view, spot.rises());
        // Content is laid out at its final size, against the edge the hub grows from.
        let seat = |w: f32, h: f32| r(
            match dock { Dock::Top | Dock::Free => view.cx() - w / 2.0, Dock::Left => view.x, Dock::Right => view.right() - w },
            if side { view.cy() - h / 2.0 } else if spot.rises() { view.bottom() - h } else { view.y },
            w,
            h,
        );
        let th_ = self.m.th;
        if let Some((t, _)) = &cover {
            self.m.th = *t;
        }
        let tint = hub.tint.value.clamp(0.0, 1.0);
        let turn = hub.turn.value.clamp(0.0, 1.0);
        let tones = [0, 1].map(|i| hub.tones[0][i].mix(hub.tones[1][i], turn));
        let full = if self.m.tinted { panels::filled(&self.m, state) } else { 0.0 };
        let (lang, fade, prev) = (self.m.lang, hub.fade.value.clamp(0.0, 1.0), hub.prev);
        let m = &mut self.m;
        let st = &mut hub.ui;
        let g = &self.g;
        let old_size = prev.map(|p| panels::size(m, p, &|s, f| g.measure(s, f)));
        let moving = hub.w.active() || hub.h.active();
        let result = hub.surf.draw(&self.g, k, None, |p| {
            let plain = ear <= 0.0 && tint <= 0.0;
            let shape = if plain { None } else { p.outline(view, rad, flare, dock) };
            // Attached to the edge it is as black as the frame of the screen.
            let back = if th_.dark && !th_.high_contrast { th_.background.mix(Color::hex(0), ear) } else { th_.background };
            let back = back.alpha(if th_.high_contrast { 1.0 } else { m.s.opacity });
            match &shape {
                Some(g) => {
                    p.fill_shape(g, back);
                    if tint > 0.0 {
                        p.blend_shape(g, view, tones, tint * m.s.opacity);
                    }
                    if th_.high_contrast {
                        p.stroke_shape(g, 2.0, th_.border);
                    }
                }
                None => p.fill(view, rad, back),
            }
            if ear <= 0.0 {
                p.stroke(view, rad, 1.0, th_.border.fade(1.4));
            }
            // While the size changes, content can reach the corners.
            let inner = if moving && plain { p.outline(view.inset(1.0), (rad - 1.0).max(0.0), f32::MIN, dock) } else { shape.clone() };
            match &inner {
                Some(g) => p.push_shape(g, whole),
                None => p.push_clip(view),
            }
            if full > 0.0 {
                let q = if side { r(view.x, view.y, view.w, view.h * full) } else { r(view.x, view.y, view.w * full, view.h) };
                p.fill(q, 0.0, Color::hex(0xFFFFFF).alpha(0.13 * tint));
            }
            let mut ui = Ui::begin(p, st, m.th, lang, motion, dt, view);
            ui.shape = shape;
            if let (Some(p), Some((w, h)), true) = (prev, old_size, fade < 0.5) {
                ui.inert = true;
                ui.p.alpha = 1.0 - fade * 2.0;
                panels::draw(&mut ui, m, p, seat(w, h));
                ui.inert = false;
            }
            ui.p.alpha = if prev.is_some() { ((fade - 0.3) / 0.7).max(0.0) } else { fade };
            let q = seat(tw, th);
            // A defect in one widget must not take the application down.
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| panels::draw(&mut ui, m, state, q)));
            if ok.is_err() {
                log("ui", format_args!("{state:?} could not be drawn"));
                m.hub.input(Input::CloseAll);
            }
            if inner.is_some() {
                p.pop_round();
            } else {
                p.pop_clip();
            }
            ui.shape = None;
            ui.p.alpha = 1.0;
            if !bubbles.is_empty() {
                ui.clip = whole;
                panels::draw_bubbles(&mut ui, m, state, &bubbles);
            }
            if matches!(state, HubState::Panel(_)) {
                ui.tooltip(if bubbles.is_empty() { view } else { whole }, now());
            }
            ui.end()
        });
        m.th = th_;
        let again = match result {
            Ok(a) => a,
            Err(e) => {
                log("ui", format_args!("drawing surface was lost: 0x{:08X}", e.code().0));
                if let Ok(s) = Surface::new(&self.g, hub.surf.w, hub.surf.h) {
                    hub.surf = s;
                }
                // Try again in a moment, but not in every frame.
                unsafe { SetTimer(Some(hub.hwnd), T_PLACE, 1000, None) };
                return false;
            }
        };
        if fade >= 1.0 {
            hub.prev = None;
        }
        let mut at = position::place(&mon, pw, ph, &spot);
        let mut following = false;
        if let Some(d) = &hub.drag {
            let fit = |v: i32, lo: i32, len: i32, size: i32| v.min(lo + len - size).max(lo);
            at.y = fit(d.at.y - (d.hold.1 * ph as f32) as i32, mon.work.y, mon.work.h, ph);
            // At a side it already clings to the edge and only slides along it.
            if attached && !side {
                at.y = mon.work.y;
            }
            if !side {
                at.x = fit(d.at.x - (d.hold.0 * pw as f32) as i32, mon.bounds.x, mon.bounds.w, pw);
            }
            following = hub.mid != (at.x + pw / 2, at.y + ph / 2);
        }
        // Flares and bubbles stay on the screen too.
        let room = if hub.drag.is_some() { mon.bounds } else { mon.work };
        let fit = |v: i32, before: i32, len: i32, lo: i32, size: i32| (v - before).min(lo + size - len).max(lo) + before;
        at.x = fit(at.x, ml, fw, room.x, room.w);
        at.y = fit(at.y, mt, fh, room.y, room.h);
        let mid = (at.x + pw / 2, at.y + ph / 2);
        if std::mem::take(&mut hub.glide) && hub.shown {
            // Continue from where it is seen now.
            for (s, (old, new)) in hub.slip.iter_mut().zip([(hub.mid.0, mid.0), (hub.mid.1, mid.1)]) {
                *s = Spring::new(s.value + (old - new) as f32);
                s.to(0.0, motion.contract());
            }
        }
        hub.mid = mid;
        hub.mid_h = ph;
        for s in &mut hub.slip {
            // The last half pixel cannot be seen.
            if s.value.abs() < 0.5 && s.velocity().abs() < 30.0 {
                *s = Spring::new(0.0);
            }
        }
        at.x += hub.slip[0].value.round() as i32;
        at.y += hub.slip[1].value.round() as i32;
        let alpha = (hub.vis.value.clamp(0.0, 1.0) * 255.0) as u8;
        push_layer(hub.hwnd, &hub.surf, at.x - ml, at.y - mt, fw, fh, alpha);
        let strength = if th_.high_contrast { 0.0 } else { self.m.s.shadow * if th_.dark { 0.62 } else { 0.34 } * (1.0 - ear) };
        let sm = (SHADOW_MARGIN * k) as i32;
        let (sw, sh) = (fw + 2 * sm, fh + 2 * sm);
        let skey = [sw, sh, (rad * k) as i32, (strength * 1000.0) as i32, ml, mt, pw, ph, bubbles.len() as i32];
        if hub.shade.w < sw || hub.shade.h < sh {
            if let Ok(s) = Surface::new(&self.g, sw.max(((tw + 2.0 * SHADOW_MARGIN) * k) as i32 + ml + mr + 8), sh.max(((th + 2.0 * SHADOW_MARGIN) * k) as i32 + mt + mb + 8)) {
                hub.shade = s;
                hub.shade_key = [0; 9];
            }
        } else if hub.shade.h > sh * 3 && !hub.h.active() && !hub.w.active() {
            if let Ok(s) = Surface::new(&self.g, sw + 8, sh + 8) {
                hub.shade = s;
                hub.shade_key = [0; 9];
            }
        }
        if skey != hub.shade_key && hub.shade.w >= sw && hub.shade.h >= sh {
            let at = (mt * hub.shade.w + ml) as usize * 4;
            if fw > pw || fh > ph {
                unsafe { std::ptr::write_bytes(hub.shade.bits, 0, (hub.shade.w * sh) as usize * 4) };
            }
            shadow(unsafe { hub.shade.bits.add(at) }, hub.shade.w, pw + 2 * sm, ph + 2 * sm, sm, rad * k, 4.0 * k, strength);
            for (_, q) in &bubbles {
                let c = (q.cx() * k + sm as f32, (q.cy() + 4.0) * k + sm as f32);
                disc_shadow(hub.shade.bits, hub.shade.w, sw, sh, c, q.w / 2.0 * k, sm, strength);
            }
            hub.shade_key = skey;
        }
        push_layer(hub.shadow, &hub.shade, at.x - ml - sm, at.y - mt - sm, sw, sh, alpha);
        if !hub.shown {
            hub.shown = true;
            unsafe {
                let f = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(hub.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
                let _ = SetWindowPos(hub.shadow, Some(hub.hwnd), 0, 0, 0, 0, f);
            }
        }
        uia::update(hub.hwnd, &hub.ui.nodes, k, hub.ui.focus);
        // Content moved under a still pointer: keep hover and hit testing truthful.
        if let Some((x, y)) = hub.ui.mouse {
            hub.ui.mouse_move(x, y, now());
        }
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        hub.frames = (hub.frames.0 + 1, hub.frames.1 + ms, hub.frames.2.max(ms));
        again || following || hub.ui.pending() || [hub.w, hub.h, hub.vis, hub.fade, hub.ear, hub.tint, hub.turn, hub.slip[0], hub.slip[1]].iter().any(|s| s.active())
    }

    fn draw_settings(&mut self) -> bool {
        let motion = self.motion();
        let Some(s) = &mut self.set else { return false };
        let t = Instant::now();
        let dt = s.last.map_or(0.008, |l| (t - l).as_secs_f32().min(0.05));
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(s.hwnd, &mut rc) };
        s.dirty = false;
        if rc.right <= 0 || rc.bottom <= 0 {
            return false;
        }
        if s.surf.w < rc.right || s.surf.h < rc.bottom {
            match Surface::new(&self.g, rc.right + 64, rc.bottom + 64) {
                Ok(n) => s.surf = n,
                Err(_) => return false,
            }
        }
        let k = s.scale;
        let view = r(0.0, 0.0, rc.right as f32 / k, rc.bottom as f32 / k);
        let (th, lang, m, ui, st) = (self.m.th, self.m.lang, &mut self.m, &mut s.ui, &mut s.st);
        let out = s.surf.draw(&self.g, k, Some(th.background), |p| {
            let mut ui = Ui::begin(p, ui, th, lang, motion, dt, view);
            settings::draw(&mut ui, m, st, view);
            ui.tooltip(view, now());
            ui.end()
        });
        match out {
            Ok(more) => {
                s.dirty = more || s.ui.pending();
                s.last = s.dirty.then_some(t);
                unsafe {
                    let dc = GetDC(Some(s.hwnd));
                    let _ = BitBlt(dc, 0, 0, rc.right, rc.bottom, Some(s.surf.dc), 0, 0, SRCCOPY);
                    ReleaseDC(Some(s.hwnd), dc);
                }
                uia::update(s.hwnd, &s.ui.nodes, k, s.ui.focus);
            }
            Err(_) => {
                if let Ok(n) = Surface::new(&self.g, s.surf.w, s.surf.h) {
                    s.surf = n;
                    s.dirty = true;
                }
            }
        }
        s.dirty
    }
}

fn refresh_rate(display: &str) -> u32 {
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let ok = unsafe { EnumDisplaySettingsW(&HSTRING::from(display), ENUM_CURRENT_SETTINGS, &mut d) }.as_bool();
    // Zero and one mean "hardware default".
    if ok && d.dmDisplayFrequency > 1 { d.dmDisplayFrequency } else { 60 }
}

/// Precise waiting between frames, without raising the system timer rate.
struct Pace(Option<HANDLE>);
impl Pace {
    fn new() -> Self {
        Self(unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok())
    }
    fn until(&self, t: Instant) {
        let left = t.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        unsafe {
            if let Some(h) = self.0 {
                let due = -(left.as_nanos() as i64 / 100).max(1);
                if SetWaitableTimer(h, &due, 0, None, None, false).is_ok() {
                    WaitForSingleObject(h, 100);
                    return;
                }
            }
        }
        std::thread::sleep(left);
    }
}

/// Queues a request to a worker; a full queue means it is already catching up.
fn drop_send(t: &SyncSender<system::Msg>, m: system::Msg) {
    let _ = t.try_send(m);
}

fn push_layer(h: HWND, s: &Surface, x: i32, y: i32, w: i32, hh: i32, alpha: u8) {
    let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
    let _ = unsafe {
        UpdateLayeredWindow(h, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: hh }), Some(s.dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA)
    };
}
