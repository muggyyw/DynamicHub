//! Small Windows helpers shared by every integration.
use hub_core::brand;
use std::{fs, io::Write, path::PathBuf, sync::{atomic::{AtomicBool, AtomicIsize, Ordering}, mpsc::{sync_channel, Receiver, SyncSender}, Mutex, OnceLock}, time::{Instant, SystemTime, UNIX_EPOCH}};
use windows::{
    core::*,
    Win32::{Foundation::*, Globalization::*, Graphics::Gdi::*, System::{Com::*, LibraryLoader::*, Registry::*, SystemInformation::*}, UI::{Shell::*, WindowsAndMessaging::*}},
};

pub const WM_BUS: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
pub const WM_SHOW: u32 = WM_APP + 3;
pub const WM_UIA_CLICK: u32 = WM_APP + 4;
pub const WM_UIA_VALUE: u32 = WM_APP + 5;
pub const WM_UIA_FOCUS: u32 = WM_APP + 6;
pub const WM_FULLSCREEN: u32 = WM_APP + 7;

pub fn hinst() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

/// Monotonic milliseconds for animation and activity deadlines.
pub fn now() -> u64 {
    static T: OnceLock<Instant> = OnceLock::new();
    T.get_or_init(Instant::now).elapsed().as_millis() as u64
}
/// Wall clock, which keeps counting while the machine sleeps.
pub fn unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
pub fn local() -> (hub_core::datetime::DateTime, u32) {
    let t = unsafe { GetLocalTime() };
    use hub_core::datetime::*;
    (
        DateTime { date: Date::new(t.wYear as i32, t.wMonth as u32, t.wDay as u32), h: t.wHour as u32, min: t.wMinute as u32 },
        t.wSecond as u32,
    )
}

/// Takes ownership of a COM-allocated string.
pub fn pwstr(p: PWSTR) -> String {
    unsafe {
        let s = if p.is_null() { String::new() } else { String::from_utf16_lossy(p.as_wide()) };
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}
pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}
/// Fills a fixed-size field of a Win32 structure, always NUL-terminated.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    dst.fill(0);
    let n = dst.len() - 1;
    for (d, c) in dst[..n].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

pub fn data_dir() -> &'static PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        // Per-user profile folder: its inherited ACL already excludes other users.
        let base = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }.map(pwstr);
        let d = base.map_or_else(|_| std::env::temp_dir(), PathBuf::from).join(brand::ID);
        let _ = fs::create_dir_all(&d);
        d
    })
}
pub fn file(name: &str) -> PathBuf {
    data_dir().join(name)
}

pub static LOGGING: AtomicBool = AtomicBool::new(true);

/// Appends one structured line. Callers must never pass clipboard text, notification
/// bodies, titles or file names.
pub fn log(area: &str, msg: impl std::fmt::Display) {
    if !LOGGING.load(Ordering::Relaxed) {
        return;
    }
    let p = file("diagnostics.log");
    if fs::metadata(&p).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = fs::rename(&p, file("diagnostics.old.log"));
    }
    let (t, s) = local();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{:04}-{:02}-{:02}T{:02}:{:02}:{s:02} [{area}] {msg}", t.date.y, t.date.m, t.date.d, t.h, t.min);
    }
}

/// Logs a failure and turns it into `None`.
pub trait Report<T> {
    fn report(self, area: &str, what: &str) -> Option<T>;
}
impl<T> Report<T> for Result<T> {
    fn report(self, area: &str, what: &str) -> Option<T> {
        self.map_err(|e| log(area, format_args!("{what} failed: 0x{:08X}", e.code().0))).ok()
    }
}

/// Starts an integration thread. A panic is logged and stays inside that thread.
pub fn spawn(name: &'static str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
            log(name, "integration stopped after an internal error");
        }
        if com {
            unsafe { CoUninitialize() };
        }
    });
    if r.is_err() {
        log(name, "thread could not start");
    }
}

/// Bounded channel from the integrations to the interface thread. The message that
/// wakes the interface is posted at most once per batch.
#[derive(Clone)]
pub struct Bus {
    tx: SyncSender<crate::model::Event>,
}
static WAKE: AtomicBool = AtomicBool::new(false);
static TARGET: AtomicIsize = AtomicIsize::new(0);

impl Bus {
    pub fn new() -> (Self, Receiver<crate::model::Event>) {
        let (tx, rx) = sync_channel(256);
        (Self { tx }, rx)
    }
    pub fn attach(hwnd: HWND) {
        TARGET.store(hwnd.0 as isize, Ordering::Release);
    }
    /// Call before draining, so events arriving during the drain wake again.
    pub fn draining() {
        WAKE.store(false, Ordering::Release);
    }
    /// Blocks when the interface is busy: a full queue slows producers, never grows.
    pub fn send(&self, e: crate::model::Event) {
        if self.tx.send(e).is_ok() && !WAKE.swap(true, Ordering::AcqRel) {
            post(TARGET.load(Ordering::Acquire), WM_BUS, 0, 0);
        }
    }
}

pub fn post(hwnd: isize, msg: u32, w: usize, l: isize) {
    if hwnd != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(w), LPARAM(l)) };
    }
}

// ----- registry -----

pub fn reg_dword(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n))
    }
    .is_ok()
    .then_some(v)
}

/// An open key below `HKEY_CURRENT_USER`.
pub struct HKey(HKEY);
impl HKey {
    pub fn open(path: &str) -> Option<Self> {
        let mut h = HKEY::default();
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ | KEY_SET_VALUE, &mut h) }.is_ok().then_some(Self(h))
    }
    pub fn create(path: &str) -> Option<Self> {
        let mut h = HKEY::default();
        unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_READ | KEY_SET_VALUE, None, &mut h, None) }
            .is_ok()
            .then_some(Self(h))
    }
    /// Names of the keys directly below, at most a thousand.
    pub fn children(&self) -> Vec<String> {
        let mut v = Vec::new();
        for i in 0..1000 {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if unsafe { RegEnumKeyExW(self.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
                break;
            }
            v.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        v
    }
    pub fn dword(&self, name: &str) -> Option<u32> {
        let (mut v, mut n) = (0u32, 4u32);
        unsafe { RegGetValueW(self.0, None, &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.is_ok().then_some(v)
    }
    pub fn text(&self, name: &str) -> Option<String> {
        let mut b = [0u16; 1024];
        let mut n = size_of_val(&b) as u32;
        unsafe { RegGetValueW(self.0, None, &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) }.is_ok().then(|| from_wide(&b))
    }
    pub fn set_dword(&self, name: &str, v: u32) -> bool {
        unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_DWORD, Some(&v.to_le_bytes())) }.is_ok()
    }
    pub fn set_text(&self, name: &str, v: &str) -> bool {
        let b: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_SZ, Some(&b)) }.is_ok()
    }
    pub fn remove(&self, name: &str) -> bool {
        unsafe { RegDeleteValueW(self.0, &HSTRING::from(name)) }.is_ok()
    }
}
impl Drop for HKey {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Whether this copy was installed as an MSIX package.
pub fn packaged() -> bool {
    let mut n = 0;
    unsafe { windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut n, None) == ERROR_INSUFFICIENT_BUFFER }
}
/// Packages register for sign-in through the task declared in their manifest.
fn startup_task(on: Option<bool>) -> Result<bool> {
    use windows::ApplicationModel::{StartupTask, StartupTaskState as S};
    let t = StartupTask::GetAsync(&HSTRING::from(brand::ID))?.join()?;
    let s = match on {
        Some(true) => t.RequestEnableAsync()?.join()?,
        Some(false) => {
            t.Disable()?;
            S::Disabled
        }
        None => t.State()?,
    };
    Ok(matches!(s, S::Enabled | S::EnabledByPolicy))
}

pub fn autostart() -> bool {
    if packaged() {
        return startup_task(None).unwrap_or(false);
    }
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(brand::ID), RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}
pub fn set_autostart(on: bool) -> bool {
    if packaged() {
        return startup_task(Some(on)) == Ok(on);
    }
    unsafe {
        let (k, n) = (HSTRING::from(RUN), HSTRING::from(brand::ID));
        if on {
            let Ok(exe) = std::env::current_exe() else { return false };
            let v: Vec<u16> = format!("\"{}\" --startup\0", exe.display()).encode_utf16().collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, &k, &n, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32).is_ok()
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, &k, &n);
            r.is_ok() || r == ERROR_FILE_NOT_FOUND
        }
    }
}

// ----- system preferences -----

pub fn system_dark() -> bool {
    reg_dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(0)
}
pub fn taskbar_dark() -> bool {
    reg_dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme") != Some(1)
}
pub fn animations_enabled() -> bool {
    let mut v = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut v).cast()), Default::default());
    }
    v.as_bool()
}
pub fn high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::*;
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let ok = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), Default::default()).is_ok() };
    ok && h.dwFlags.contains(HCF_HIGHCONTRASTON)
}
pub fn sys_color(i: SYS_COLOR_INDEX) -> hub_core::theme::Color {
    let c = unsafe { GetSysColor(i) };
    hub_core::theme::Color::hex((c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF))
}
pub fn system_turkish() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}
pub fn system_h24() -> bool {
    let mut b = [0u16; 80];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_STIMEFORMAT, Some(&mut b)) };
    let s = from_wide(&b);
    s.is_empty() || s.contains('H')
}
fn version_text(n: &str) -> Option<String> {
    let (mut b, mut len) = ([0u16; 64], 128u32);
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), &HSTRING::from(n), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut len))
    }
    .is_ok()
    .then(|| from_wide(&b))
}
/// The registry still calls Windows 11 "10"; the build number tells them apart.
pub fn windows_10() -> bool {
    static V: OnceLock<bool> = OnceLock::new();
    *V.get_or_init(|| version_text("CurrentBuildNumber").and_then(|b| b.parse::<u32>().ok()).is_some_and(|b| b < 22000))
}
pub fn windows_version() -> String {
    let build = version_text("CurrentBuildNumber").unwrap_or_default();
    let n = if windows_10() { "10" } else { "11" };
    let v = version_text("DisplayVersion").map_or(String::new(), |v| format!("{v} "));
    format!("Windows {n} {v}(build {build})")
}

pub fn rect(q: RECT) -> hub_core::position::Rect {
    hub_core::position::Rect { x: q.left, y: q.top, w: q.right - q.left, h: q.bottom - q.top }
}

pub fn monitors() -> Vec<hub_core::position::Monitor> {
    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<hub_core::position::Monitor>);
        v.extend(monitor(m));
        true.into()
    }
    let mut v = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&raw mut v as isize));
    }
    v
}
pub fn monitor(m: HMONITOR) -> Option<hub_core::position::Monitor> {
    use windows::Win32::UI::HiDpi::*;
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let (mut x, mut y) = (96, 96);
    unsafe {
        if !GetMonitorInfoW(m, (&raw mut i).cast()).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    Some(hub_core::position::Monitor {
        name: from_wide(&i.szDevice),
        bounds: rect(i.monitorInfo.rcMonitor),
        work: rect(i.monitorInfo.rcWork),
        dpi: x.max(48),
        primary: i.monitorInfo.dwFlags & 1 != 0,
    })
}

/// Waits longer each time before a Windows service that does not answer is asked again.
#[derive(Default)]
pub struct Patience(u32);
impl Patience {
    pub fn first(&self) -> bool {
        self.0 == 0
    }
    /// False when the thread should end. Messages that arrive meanwhile go to `keep`,
    /// which answers whether to go on.
    pub fn wait<T>(&mut self, rx: &std::sync::mpsc::Receiver<T>, mut keep: impl FnMut(T) -> bool) -> bool {
        use std::{sync::mpsc::RecvTimeoutError::*, time::{Duration, Instant}};
        let until = Instant::now() + Duration::from_secs(10 << self.0.min(5));
        self.0 += 1;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(m) => {
                    if !keep(m) {
                        return false;
                    }
                }
                Err(Timeout) => return true,
                Err(Disconnected) => return false,
            }
        }
        true
    }
}

/// Whether Windows knows this program as a game; the Game Bar keeps the list.
fn known_game(path: &str) -> bool {
    let root = w!(r"System\GameConfigStore\Children");
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, root, None, KEY_READ, &mut k).is_err() {
            return false;
        }
        let mut found = false;
        for i in 0..2000 {
            let (mut n, mut len) = ([0u16; 128], 128u32);
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            let (mut b, mut size) = ([0u16; 1024], 2048u32);
            if RegGetValueW(k, PCWSTR(n.as_ptr()), w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)).is_ok() && from_wide(&b).eq_ignore_ascii_case(path) {
                found = true;
                break;
            }
        }
        let _ = RegCloseKey(k);
        found
    }
}

/// Whether the window belongs to a game. The last answer is kept: it is asked for at every move.
pub fn is_game(h: HWND) -> bool {
    static LAST: Mutex<(u32, bool)> = Mutex::new((0, false));
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == 0 {
        return false;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != pid {
        *last = (pid, crate::shell::process_path(pid).is_some_and(|p| known_game(&p.to_string_lossy())));
    }
    last.1
}

/// Games keep the pointer inside their window; ordinary programs hardly ever do.
pub fn pointer_confined() -> bool {
    let mut q = RECT::default();
    unsafe {
        GetClipCursor(&mut q).is_ok()
            && (q.right - q.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || q.bottom - q.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}
