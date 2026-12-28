//! Test helper: registers a real Windows media session (no sound needed) and
//! reacts to play and pause, so the media widget can be verified end to end.
//! With a picture as argument it plays a longer piece with that artwork, half way through.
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
        let text = |n, d: &str| HSTRING::from(std::env::args().nth(n).unwrap_or(d.into()));
        d.MusicProperties()?.SetTitle(&text(2, "Verification tone"))?;
        d.MusicProperties()?.SetArtist(&text(3, "Test session"))?;
        let art = std::env::args().nth(1).and_then(|p| std::fs::read(p).ok());
        if let Some(px) = &art {
            use windows::Storage::Streams::*;
            let s = InMemoryRandomAccessStream::new()?;
            let w = DataWriter::CreateDataWriter(&s)?;
            w.WriteBytes(px)?;
            w.StoreAsync()?.join()?;
            w.DetachStream()?;
            s.Seek(0)?;
            d.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&s)?)?;
            let t = SystemMediaTransportControlsTimelineProperties::new()?;
            let secs = |s: i64| windows::Foundation::TimeSpan { Duration: s * 10_000_000 };
            t.SetEndTime(secs(226))?;
            t.SetMaxSeekTime(secs(226))?;
            t.SetPosition(secs(84))?;
            c.UpdateTimelineProperties(&t)?;
        }
        d.Update()?;
        c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
        SetTimer(Some(h), 1, if art.is_some() { 1_500_000 } else { 60_000 }, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() && m.message != WM_TIMER {
            DispatchMessageW(&m);
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
