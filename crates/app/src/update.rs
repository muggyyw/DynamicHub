//! New versions from the Microsoft Store. Only the copy installed from there asks: the
//! Store tells whether there is one, and Windows downloads, checks and installs it.
use crate::model::Event;
use crate::win::*;
use windows_collections::IIterable;
use windows_future::AsyncOperationProgressHandler;
use windows::{
    core::*,
    ApplicationModel::{Package, PackageSignatureKind},
    Services::Store::*,
    Win32::{
        Foundation::HWND,
        System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT},
        UI::Shell::IInitializeWithWindow,
    },
};

/// Wait after the start: signing in is busy enough.
pub const FIRST_MS: u64 = 2 * 60_000;
/// How long the Store may take to answer.
pub const PATIENCE_MS: u64 = 2 * 60_000;
pub const DAY_MS: u64 = 24 * 3_600_000;
/// After a failed look, for example without a connection.
pub const RETRY_MS: u64 = 4 * 3_600_000;
/// Page of this program in the Store app, for when Windows cannot install it from here.
pub const PAGE: &str = "ms-windows-store://pdp/?ProductId=9MVFVFSNPVFW";

pub type Found = Vec<StorePackageUpdate>;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum State {
    /// Not a copy from the Store.
    #[default]
    None,
    Unknown,
    Looking,
    Current,
    Available,
    /// Share that is done.
    Installing(f32),
    Failed,
}
impl State {
    pub fn installing(self) -> bool {
        matches!(self, Self::Installing(_))
    }
}

pub enum Answer {
    Checked(Option<Found>),
    Failed,
    Progress(f32),
    /// The user said no in the dialog of Windows.
    Cancelled,
    Done,
}

/// The interface of the Store works only with a licence from there, which copies
/// installed in another way do not have.
pub fn from_store() -> bool {
    packaged() && Package::Current().and_then(|p| p.SignatureKind()).is_ok_and(|k| k == PackageSignatureKind::Store)
}

pub fn look(bus: &Bus, owner: HWND) {
    let (bus, owner) = (bus.clone(), owner.0 as isize);
    spawn("update", move || {
        let r = (|| {
            let c = StoreContext::GetDefault()?;
            // Desktop programs have to name a window, even though none is shown for this.
            let _ = c.cast::<IInitializeWithWindow>().and_then(|w| unsafe { w.Initialize(HWND(owner as _)) });
            let v = c.GetAppAndOptionalStorePackageUpdatesAsync()?.join()?;
            let v: Found = v.into_iter().collect();
            Ok::<_, Error>((!v.is_empty()).then_some(v))
        })();
        bus.send(Event::Update(match r {
            Ok(v) => {
                log("update", if v.is_some() { "the Store has a new version" } else { "up to date" });
                Answer::Checked(v)
            }
            Err(e) => {
                log("update", format_args!("the Store did not answer: 0x{:08X}", e.code().0));
                Answer::Failed
            }
        }));
    });
}

/// Windows asks for confirmation, so this belongs on the interface thread. The answer
/// arrives later, or never: installing ends the program. False if it could not begin.
pub fn install(bus: &Bus, owner: HWND, found: &[StorePackageUpdate]) -> bool {
    let r = (|| {
        let c = StoreContext::GetDefault()?;
        unsafe {
            c.cast::<IInitializeWithWindow>()?.Initialize(owner)?;
            // Windows starts the new version after it closed the old one.
            RegisterApplicationRestart(w!("--updated"), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT)?;
        }
        c.RequestDownloadAndInstallStorePackageUpdatesAsync(&IIterable::from(found.iter().cloned().map(Some).collect::<Vec<_>>()))
    })();
    let op = match r {
        Ok(op) => op,
        Err(e) => {
            log("update", format_args!("could not be started: 0x{:08X}", e.code().0));
            return false;
        }
    };
    let bus = bus.clone();
    spawn("update", move || {
        let b = bus.clone();
        let _ = op.SetProgress(&AsyncOperationProgressHandler::new(move |_, s: Ref<StorePackageUpdateStatus>| {
            b.send(Event::Update(Answer::Progress(s.PackageDownloadProgress as f32)));
            Ok(())
        }));
        let r = op.join().and_then(|r| r.OverallState());
        log("update", format_args!("ended: {r:?}"));
        bus.send(Event::Update(match r {
            Ok(StorePackageUpdateState::Completed) => Answer::Done,
            Ok(StorePackageUpdateState::Canceled) => Answer::Cancelled,
            _ => Answer::Failed,
        }));
    });
    true
}
