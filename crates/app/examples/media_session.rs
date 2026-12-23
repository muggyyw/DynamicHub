//! Test helper: registers a real Windows media session (no sound needed) and
//! reacts to play and pause, so the media widget can be verified end to end.
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::{
        core::*,
        Foundation::TypedEventHandler,
        Media::*,
        Win32::{System::WinRT::*, UI::WindowsAndMessaging::*},
    };
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("media test"), WS_OVERLAPPEDWINDOW, 0, 0, 200, 100, None, None, None, None)?;
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let c: SystemMediaTransportControls = interop.GetForWindow(h)?;
        c.SetIsEnabled(true)?;
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.SetIsNextEnabled(true)?;
        c.ButtonPressed(&TypedEventHandler::new(|c: Ref<SystemMediaTransportControls>, e: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let status = match e.ok()?.Button()? {
                SystemMediaTransportControlsButton::Pause => MediaPlaybackStatus::Paused,
                _ => MediaPlaybackStatus::Playing,
            };
            c.ok()?.SetPlaybackStatus(status)
        }))?;
        let d = c.DisplayUpdater()?;
        d.SetType(MediaPlaybackType::Music)?;
        d.MusicProperties()?.SetTitle(h!("Verification tone"))?;
        d.MusicProperties()?.SetArtist(h!("Test session"))?;
        d.Update()?;
        c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
        SetTimer(Some(h), 1, 60_000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() && m.message != WM_TIMER {
            DispatchMessageW(&m);
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
