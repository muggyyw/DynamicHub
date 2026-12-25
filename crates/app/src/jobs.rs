//! Background work started by the user: file transfers and downloads.
use crate::model::Event;
use crate::{model::*, win::*};
use hub_core::transfer::{self, Collision, Job};
use std::{io, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, mpsc::*, Arc}, time::Duration};
use windows::{
    core::*,
    Win32::{Foundation::*, Networking::BackgroundIntelligentTransferService::*, Storage::FileSystem::*, System::Com::*, UI::Shell::*},
};

// ----- file transfers -----

/// Uses the Windows copy engine: keeps attributes, alternate streams such as the
/// "downloaded from the internet" mark, and stops promptly when cancelled.
fn copy_win(from: &Path, to: &Path, cb: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
    struct Ctx<'a>(&'a mut dyn FnMut(u64) -> bool);
    unsafe extern "system" fn progress(
        _: i64, done: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, ctx: *const core::ffi::c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        let c = &mut *(ctx as *mut Ctx);
        if (c.0)(done.max(0) as u64) { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
    }
    let mut c = Ctx(cb);
    let r = unsafe {
        CopyFileExW(&HSTRING::from(from.as_os_str()), &HSTRING::from(to.as_os_str()), Some(progress), Some((&raw mut c).cast()), None, COPYFILE_FLAGS(0))
    };
    match r {
        Ok(()) => Ok(true),
        Err(e) if e.code() == ERROR_REQUEST_ABORTED.to_hresult() => Ok(false),
        Err(e) => Err(io::Error::from_raw_os_error(e.code().0 & 0xFFFF)),
    }
}

pub fn plan(bus: &Bus, job: Job) {
    let bus = bus.clone();
    spawn("transfer", move || bus.send(Event::Planned(job.id, transfer::plan(&job))));
}

pub fn run(bus: &Bus, job: Job, plan: transfer::Plan, on: Collision, cancel: Arc<AtomicBool>) {
    let bus = bus.clone();
    spawn("transfer", move || {
        let mut last = 0;
        let o = transfer::run(&job, &plan, on, &copy_win, &mut |p| {
            // Ten updates a second are smooth and cost nothing.
            if now() >= last + 100 || p.done == p.total {
                last = now();
                bus.send(Event::Progress(job.id, p.clone()));
            }
            !cancel.load(Ordering::Relaxed)
        });
        bus.send(Event::Finished(job.id, o));
    });
}

// ----- downloads through BITS, which resumes after network loss, sleep and restart -----

pub fn start_downloads(bus: Bus) -> SyncSender<DlCmd> {
    let (tx, rx) = sync_channel(64);
    spawn("downloads", move || {
        if let Err(e) = downloads(&bus, &rx) {
            log("downloads", format_args!("service unavailable: 0x{:08X}", e.code().0));
            bus.send(Event::DownloadError(String::new()));
        }
    });
    tx
}

/// File name from the address, safe on Windows. `None` unless it is http(s).
pub fn download_name(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host.is_empty() || url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let raw = path.split(['?', '#']).next()?.rsplit('/').next()?;
    let b = raw.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    let s: String = String::from_utf8_lossy(&out)
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .take(120)
        .collect();
    let s = s.trim_matches([' ', '.']).to_owned();
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit();
    Some(if s.is_empty() || reserved { "download".into() } else { s })
}

fn job_name() -> HSTRING {
    format!("{} download", hub_core::brand::PRODUCT).into()
}

fn downloads(bus: &Bus, rx: &Receiver<DlCmd>) -> Result<()> {
    let m: IBackgroundCopyManager = unsafe { CoCreateInstance(&BackgroundCopyManager, None, CLSCTX_LOCAL_SERVER)? };
    let mut list: Vec<(IBackgroundCopyJob, Download)> = Vec::new();
    // Pick up what a previous run left behind.
    unsafe {
        let e = m.EnumJobs(0)?;
        loop {
            let (mut j, mut n) = ([None], 0);
            if e.Next(&mut j, &mut n).is_err() || n == 0 {
                break;
            }
            let Some(j) = j[0].take() else { break };
            if j.GetDisplayName().map(pwstr).is_ok_and(|n| job_name() == n.as_str()) {
                list.extend(describe(&j).map(|d| (j, d)));
            }
        }
    }
    let mut sent = false;
    loop {
        for (j, d) in &mut list {
            if !matches!(d.state, DlState::Done) {
                update(j, d);
            }
        }
        if !list.is_empty() || sent {
            bus.send(Event::Downloads(list.iter().map(|x| x.1.clone()).collect()));
            sent = !list.is_empty();
        }
        let busy = list.iter().any(|x| matches!(x.1.state, DlState::Active | DlState::Waiting));
        let c = if busy {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return Ok(()),
            }
        } else {
            match rx.recv() {
                Ok(c) => c,
                Err(_) => return Ok(()),
            }
        };
        let find = |list: &[(IBackgroundCopyJob, Download)], id: &str| list.iter().position(|x| x.1.id == id);
        unsafe {
            match c {
                DlCmd::Add(url) => match add(&m, &url) {
                    Ok(x) => list.push(x),
                    Err(e) => {
                        log("downloads", format_args!("could not start: 0x{:08X}", e.code().0));
                        bus.send(Event::DownloadError(url));
                    }
                },
                DlCmd::Pause(id) => {
                    if let Some(i) = find(&list, &id) {
                        let _ = list[i].0.Suspend();
                    }
                }
                DlCmd::Resume(id) => {
                    if let Some(i) = find(&list, &id) {
                        let _ = list[i].0.Resume();
                    }
                }
                DlCmd::Cancel(id) => {
                    if let Some(i) = find(&list, &id) {
                        let (j, d) = list.remove(i);
                        if d.state != DlState::Done {
                            let _ = j.Cancel();
                        }
                        sent = true;
                    }
                }
            }
        }
    }
}

fn describe(j: &IBackgroundCopyJob) -> Option<Download> {
    unsafe {
        let f = j.EnumFiles().ok()?;
        let (mut o, mut n) = ([None], 0);
        f.Next(&mut o, &mut n).ok()?;
        let path: PathBuf = pwstr(o[0].take()?.GetLocalName().ok()?).into();
        Some(Download {
            id: format!("{:?}", j.GetId().ok()?),
            name: path.file_name()?.to_string_lossy().into_owned(),
            path,
            done: 0,
            total: None,
            rate: 0.0,
            state: DlState::Waiting,
            error: String::new(),
        })
    }
}

fn add(m: &IBackgroundCopyManager, url: &str) -> Result<(IBackgroundCopyJob, Download)> {
    let name = download_name(url).ok_or(E_INVALIDARG)?;
    unsafe {
        let dir: PathBuf = pwstr(SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None)?).into();
        let mut path = dir.join(name);
        if path.exists() {
            path = transfer::unique(&path);
        }
        let (mut id, mut j) = (GUID::zeroed(), None);
        m.CreateJob(&job_name(), BG_JOB_TYPE_DOWNLOAD, &mut id, &mut j)?;
        let j = j.ok_or(E_FAIL)?;
        let ready = (|| {
            j.AddFile(&HSTRING::from(url), &HSTRING::from(path.as_os_str()))?;
            j.SetPriority(BG_JOB_PRIORITY_FOREGROUND)?;
            j.Resume()
        })();
        if let Err(e) = ready {
            let _ = j.Cancel();
            return Err(e);
        }
        let d = describe(&j).ok_or(E_FAIL)?;
        Ok((j, d))
    }
}

fn update(j: &IBackgroundCopyJob, d: &mut Download) {
    unsafe {
        let mut p = BG_JOB_PROGRESS::default();
        if j.GetProgress(&mut p).is_ok() {
            // What was there at the first look did not arrive in the last half second.
            let delta = if d.done == 0 { 0.0 } else { p.BytesTransferred.saturating_sub(d.done) as f64 * 2.0 };
            d.rate = if d.rate == 0.0 { delta } else { d.rate * 0.7 + delta * 0.3 };
            d.done = p.BytesTransferred;
            d.total = (p.BytesTotal != u64::MAX).then_some(p.BytesTotal);
        }
        d.state = match j.GetState().unwrap_or(BG_JOB_STATE_ERROR) {
            BG_JOB_STATE_TRANSFERRED => {
                // The file appears under its final name only now.
                if j.Complete().is_ok() { DlState::Done } else { DlState::Failed }
            }
            BG_JOB_STATE_ERROR => {
                d.error = j.GetError().and_then(|e| e.GetErrorDescription(0)).map(|s| pwstr(s).trim().to_owned()).unwrap_or_default();
                DlState::Failed
            }
            BG_JOB_STATE_SUSPENDED => DlState::Paused,
            BG_JOB_STATE_TRANSFERRING => DlState::Active,
            _ => DlState::Waiting,
        };
        if d.state != DlState::Active {
            d.rate = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_names_are_safe() {
        let n = |u: &str| download_name(u);
        assert_eq!(n("https://x.org/a/b%20c.zip?q=1"), Some("b c.zip".into()));
        assert_eq!(n("https://x.org/%2e%2e%2fevil.exe"), Some("_evil.exe".into()));
        assert_eq!(n("https://x.org"), Some("download".into()));
        assert_eq!(n("https://x.org/NUL.txt"), Some("download".into()));
        for bad in ["file:///c:/x", "ftp://x/y", "https://", "https://a b/c", "x"] {
            assert_eq!(n(bad), None, "{bad}");
        }
    }

    #[test]
    fn windows_copy_engine_reports_and_cancels() {
        let d = std::env::temp_dir().join(format!("hub-copy-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("ğ.bin"), d.join("b.bin"));
        std::fs::write(&a, vec![1u8; 5 << 20]).unwrap();
        let mut last = 0;
        assert!(copy_win(&a, &b, &mut |n| { last = n; true }).unwrap());
        assert_eq!(last, 5 << 20);
        assert_eq!(std::fs::read(&b).unwrap().len(), 5 << 20);
        std::fs::remove_file(&b).unwrap();
        assert!(!copy_win(&a, &b, &mut |_| false).unwrap());
        assert!(!b.exists());
        assert!(copy_win(&d.join("none"), &b, &mut |_| true).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn protected_data_round_trips_and_detects_damage() {
        let mut p = crate::shell::protect("gizli ş".as_bytes()).unwrap();
        assert!(!p.windows(5).any(|w| w == b"gizli"));
        assert_eq!(crate::shell::unprotect(&p).unwrap(), "gizli ş".as_bytes());
        let n = p.len() - 1;
        p[n] ^= 0xFF;
        assert!(crate::shell::unprotect(&p).is_none());
    }
}
