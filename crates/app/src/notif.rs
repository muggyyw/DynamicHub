//! Notifications of other apps through `UserNotificationListener`, the supported API.
//! Windows asks the user for consent; without it nothing is read.
use crate::model::Event;
use crate::{model::*, win::*};
use std::{collections::HashMap, sync::mpsc::*, time::Duration};
use windows::{
    core::*,
    Foundation::TypedEventHandler,
    UI::Notifications::{Management::*, *},
};

/// How often to look whether permission was given in the Windows settings.
const RECHECK: Duration = Duration::from_secs(4);
/// Failed readings in a row before the hub says so.
const PATIENCE: u32 = 4;

pub enum Msg {
    /// The user answered the Windows consent prompt.
    Answered(Access),
    Check,
    Dismiss(u32),
    Clear,
    Stop,
}

pub fn start(bus: Bus) -> SyncSender<Msg> {
    let (tx, rx) = sync_channel(64);
    let wake = tx.clone();
    spawn("notifications", move || {
        if let Err(e) = run(&bus, &rx, &wake) {
            log("notifications", format_args!("listener unavailable: 0x{:08X}", e.code().0));
            bus.send(Event::Toasts(Access::Unavailable, vec![]));
        }
    });
    tx
}

/// Shows the Windows consent prompt if needed. Windows requires this to be called on
/// the interface thread; the answer arrives later.
pub fn ask(tx: &SyncSender<Msg>) {
    log("notifications", "asking Windows for permission");
    let tx = tx.clone();
    let r = (|| {
        UserNotificationListener::Current()?.RequestAccessAsync()?.when(move |r| {
            if let Ok(s) = r {
                let _ = tx.try_send(Msg::Answered(access(s)));
            }
        })
    })();
    if let Err(e) = r {
        log("notifications", format_args!("consent could not be requested: 0x{:08X}", e.code().0));
    }
}

fn access(s: UserNotificationListenerAccessStatus) -> Access {
    match s {
        UserNotificationListenerAccessStatus::Allowed => Access::Allowed,
        UserNotificationListenerAccessStatus::Denied => Access::Denied,
        _ => Access::Unknown,
    }
}

fn run(bus: &Bus, rx: &Receiver<Msg>, wake: &SyncSender<Msg>) -> Result<()> {
    let l = UserNotificationListener::Current()?;
    let mut state = access(l.GetAccessStatus()?);
    let mut icons: HashMap<String, Option<crate::gfx::Img>> = HashMap::new();
    let mut ids: Option<Vec<u32>> = None;
    let mut event: Option<i64> = None;
    let mut tried = false;
    let mut told = None;
    let mut failed = 0;
    loop {
        if state == Access::Allowed && !tried {
            tried = true;
            let w = wake.clone();
            // Only packaged installations receive this event.
            event = l.NotificationChanged(&TypedEventHandler::new(move |_, _| {
                let _ = w.try_send(Msg::Check);
                Ok(())
            })).ok();
            log("notifications", if event.is_some() { "event driven" } else { "no change events; checking every second" });
        }
        if state == Access::Allowed {
            told = Some(state);
            // The Windows service behind this restarts now and then: keep trying.
            match read(&l, &mut icons) {
                Ok(list) => {
                    if failed >= PATIENCE {
                        log("notifications", "working again");
                    }
                    failed = 0;
                    let new: Vec<u32> = list.iter().map(|t| t.id).collect();
                    if ids.as_ref() != Some(&new) {
                        ids = Some(new);
                        bus.send(Event::Toasts(state, list));
                    }
                }
                Err(e) => {
                    failed += 1;
                    if failed == PATIENCE {
                        log("notifications", format_args!("cannot be read for now: 0x{:08X}", e.code().0));
                        ids = None;
                        bus.send(Event::Toasts(Access::Unavailable, vec![]));
                    }
                }
            }
        } else if ids.take().is_some() || told != Some(state) {
            told = Some(state);
            log("notifications", format_args!("permission: {state:?}"));
            bus.send(Event::Toasts(state, vec![]));
        }
        let m = if state == Access::Allowed && (event.is_none() || failed > 0) {
            match rx.recv_timeout(Duration::from_secs(if failed < PATIENCE { 1 } else { 10 })) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => Msg::Check,
                Err(_) => return Ok(()),
            }
        } else if state != Access::Allowed {
            match rx.recv_timeout(RECHECK) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => {
                    if let Ok(s) = l.GetAccessStatus() {
                        state = access(s);
                    }
                    Msg::Check
                }
                Err(_) => return Ok(()),
            }
        } else {
            rx.recv().unwrap_or(Msg::Stop)
        };
        match m {
            Msg::Stop => {
                if let Some(t) = event {
                    let _ = l.RemoveNotificationChanged(t);
                }
                return Ok(());
            }
            Msg::Answered(a) => {
                state = a;
                ids = None;
                // With access, the list itself follows: an empty one first would make all of it look new.
                if state != Access::Allowed {
                    told = Some(state);
                    log("notifications", format_args!("answer: {state:?}"));
                    bus.send(Event::Toasts(state, vec![]));
                }
            }
            Msg::Dismiss(id) => drop(l.RemoveNotification(id)),
            Msg::Clear => drop(l.ClearNotifications()),
            Msg::Check => {}
        }
    }
}

fn read(l: &UserNotificationListener, icons: &mut HashMap<String, Option<crate::gfx::Img>>) -> Result<Vec<Toast>> {
    let mut v = Vec::new();
    for n in l.GetNotificationsAsync(NotificationKinds::Toast)?.join()? {
        // One malformed notification must not hide the others.
        let Ok(id) = n.Id() else { continue };
        let info = n.AppInfo();
        let app = info.as_ref().ok().and_then(|a| a.DisplayInfo().ok()).and_then(|d| d.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default();
        let app_id = info.as_ref().ok().and_then(|a| a.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
        if !icons.contains_key(&app) {
            if icons.len() > 60 {
                icons.clear();
            }
            let i = (|| {
                let logo = info.ok()?.DisplayInfo().ok()?.GetLogo(windows::Foundation::Size { Width: 48.0, Height: 48.0 }).ok()?;
                let s = logo.OpenReadAsync().ok()?.join().ok()?;
                let st = unsafe { windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream(&s).ok()? };
                crate::shell::decode_stream(&st, 48).ok()
            })();
            icons.insert(app.clone(), i);
        }
        let mut text = n
            .Notification()
            .and_then(|n| n.Visual())
            .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
            .and_then(|b| b.GetTextElements())
            .map(|t| t.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter();
        v.push(Toast {
            id,
            app_id,
            icon: icons.get(&app).cloned().flatten(),
            app,
            title: text.next().unwrap_or_default(),
            body: text.collect::<Vec<_>>().join("\n"),
        });
        if v.len() >= 100 {
            break;
        }
    }
    v.sort_by_key(|t| std::cmp::Reverse(t.id));
    Ok(v)
}
