//! Holds Windows' own notification banners and sounds back while the hub shows
//! notifications. It uses the per-app values behind "Show notification banners" and
//! "Play a sound" on the Windows settings page. Notifications still arrive and still
//! collect in the Windows notification centre.
//!
//! (Windows' "Do not disturb" would be simpler, but it has no public interface, and
//! switching it through the private one restarts the Windows notification service.)
//!
//! What was there before is recorded in a file *before* anything changes. It is put
//! back when the hub hides or closes, and after a crash by the next start or by
//! `--quit`, which the installer and uninstaller run.
use crate::win::{file, log, packaged, spawn, HKey};
use hub_core::store;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Mutex,
};

const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNER: &str = "ShowBanner";
const SOUND: &str = "SoundFile";

/// One app as it was before; `None` means the value did not exist.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Before {
    app: String,
    banner: Option<u32>,
    sound: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum State {
    Off,
    Held,
    Failed,
}
static STATE: AtomicU8 = AtomicU8::new(0);
/// The wish that counts; workers apply the newest one.
static WANT: AtomicBool = AtomicBool::new(false);
static BUSY: Mutex<()> = Mutex::new(());

pub fn state() -> State {
    match STATE.load(Ordering::Acquire) {
        1 => State::Held,
        2 => State::Failed,
        _ => State::Off,
    }
}

/// Returns at once; `done` runs afterwards. `apps` are senders seen by the hub, in case
/// Windows has not listed them yet.
pub fn want(on: bool, apps: Vec<String>, done: impl FnOnce() + Send + 'static) {
    WANT.store(on, Ordering::Release);
    spawn("quiet", move || {
        apply(apps);
        done();
    });
}

/// Puts Windows back before the program ends.
pub fn release() {
    WANT.store(false, Ordering::Release);
    apply(vec![]);
}

fn apply(apps: Vec<String>) {
    let Ok(_one) = BUSY.lock() else { return };
    let path = file("quiet.json");
    let s = if WANT.load(Ordering::Acquire) {
        // A package writes to a private copy of the registry, which Windows ignores.
        if !packaged() && hold(&path, apps) { State::Held } else { State::Failed }
    } else {
        if path.exists() {
            restore(&path);
        }
        State::Off
    };
    if s != state() {
        log("quiet", format_args!("{s:?}"));
    }
    STATE.store(s as u8, Ordering::Release);
}

fn hold(path: &std::path::Path, seen: Vec<String>) -> bool {
    let mut kept: Vec<Before> = store::load(path).0;
    let mut apps = HKey::open(ROOT).map(|k| k.children()).unwrap_or_default();
    for a in seen {
        if !a.is_empty() && !apps.iter().any(|x| x.eq_ignore_ascii_case(&a)) {
            apps.push(a);
        }
    }
    let mut new = Vec::new();
    for app in apps {
        // Recorded earlier: whatever is there now is the user's own later choice.
        if kept.iter().any(|b| b.app.eq_ignore_ascii_case(&app)) {
            continue;
        }
        let k = HKey::open(&format!("{ROOT}\\{app}"));
        let banner = k.as_ref().and_then(|k| k.dword(BANNER));
        if banner == Some(0) {
            continue;
        }
        let sound = k.as_ref().and_then(|k| k.text(SOUND));
        new.push(Before { app, banner, sound });
    }
    if new.is_empty() {
        return true;
    }
    kept.extend(new.iter().cloned());
    if store::save(path, &kept).is_err() {
        return false;
    }
    let mut ok = true;
    for b in &new {
        ok &= HKey::create(&format!("{ROOT}\\{}", b.app)).is_some_and(|k| k.set_dword(BANNER, 0) && k.set_text(SOUND, ""));
    }
    ok
}

fn restore(path: &std::path::Path) {
    for b in store::load::<Vec<Before>>(path).0 {
        let Some(k) = HKey::open(&format!("{ROOT}\\{}", b.app)) else { continue };
        // Only undo what is still ours.
        if k.dword(BANNER) == Some(0) {
            match b.banner {
                Some(v) => k.set_dword(BANNER, v),
                None => k.remove(BANNER),
            };
        }
        if k.text(SOUND).is_some_and(|s| s.is_empty()) {
            match &b.sound {
                Some(v) => k.set_text(SOUND, v),
                None => k.remove(SOUND),
            };
        }
    }
    store::remove(path);
}
