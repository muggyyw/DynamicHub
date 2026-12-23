//! Global media sessions (Spotify, browsers, players) through the documented WinRT API.
use crate::model::Event;
use crate::{model::*, shell, win::*};
use std::{collections::HashMap, sync::mpsc::*, time::Duration};
use windows::{
    core::*,
    Foundation::TypedEventHandler,
    Media::Control::*,
    Storage::Streams::*,
    Win32::{Media::Audio::{Endpoints::*, *}, System::Com::*, System::WinRT::*},
};

type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Sess = GlobalSystemMediaTransportControlsSession;
type Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;

pub fn start(bus: Bus) -> SyncSender<MediaCmd> {
    let (tx, rx) = sync_channel(64);
    let wake = tx.clone();
    spawn("media", move || {
        if let Err(e) = run(&bus, &rx, &wake) {
            log("media", format_args!("sessions unavailable: 0x{:08X}", e.code().0));
        }
    });
    tx
}

fn run(bus: &Bus, rx: &Receiver<MediaCmd>, wake: &SyncSender<MediaCmd>) -> Result<()> {
    let m = Manager::RequestAsync()?.join()?;
    let ping = |w: &SyncSender<MediaCmd>| {
        let w = w.clone();
        // A full queue already guarantees another refresh.
        move || drop(w.try_send(MediaCmd::Refresh))
    };
    let p = ping(wake);
    m.SessionsChanged(&TypedEventHandler::new(move |_, _| { p(); Ok(()) }))?;
    let p = ping(wake);
    m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { p(); Ok(()) }))?;

    let mut watched: Vec<(Sess, [i64; 3])> = Vec::new();
    let mut art: HashMap<String, (String, Option<crate::gfx::Img>)> = HashMap::new();
    let mut chosen: Option<String> = None;
    let mut meter: Option<IAudioMeterInformation> = None;
    let mut visual = false;
    let mut dirty = true;
    loop {
        if dirty {
            for (s, t) in watched.drain(..) {
                let _ = s.RemoveMediaPropertiesChanged(t[0]);
                let _ = s.RemovePlaybackInfoChanged(t[1]);
                let _ = s.RemoveTimelinePropertiesChanged(t[2]);
            }
            let list: Vec<Sess> = m.GetSessions()?.into_iter().collect();
            for s in &list {
                let (a, b, c) = (ping(wake), ping(wake), ping(wake));
                let t = [
                    s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { a(); Ok(()) }))?,
                    s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { b(); Ok(()) }))?,
                    s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { c(); Ok(()) }))?,
                ];
                watched.push((s.clone(), t));
            }
            let sys = m.GetCurrentSession().ok().and_then(|s| s.SourceAppUserModelId().ok()).map(|s| s.to_string());
            let sessions: Vec<Session> = list.iter().filter_map(|s| read(s, &mut art).ok()).collect();
            art.retain(|k, _| sessions.iter().any(|s| s.id == *k));
            let find = |id: &Option<String>| id.as_ref().and_then(|id| sessions.iter().position(|s| s.id == *id));
            if find(&chosen).is_none() {
                chosen = None;
            }
            let current = find(&chosen)
                .or_else(|| find(&sys).filter(|&i| sessions[i].playing))
                .or_else(|| sessions.iter().position(|s| s.playing))
                .or_else(|| find(&sys))
                .unwrap_or(0);
            bus.send(Event::Media(Media { sessions, current }));
            dirty = false;
        }
        let msg = if visual {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Err(RecvTimeoutError::Timeout) => {
                    if meter.is_none() {
                        meter = open_meter().ok();
                    }
                    // Only the peak level is read. No audio is captured.
                    match meter.as_ref().map(|m| unsafe { m.GetPeakValue() }) {
                        Some(Ok(v)) => bus.send(Event::Peak(v)),
                        _ => {
                            meter = None;
                            std::thread::sleep(Duration::from_millis(500));
                        }
                    }
                    continue;
                }
                r => r.ok(),
            }
        } else {
            rx.recv().ok()
        };
        let Some(first) = msg else { return Ok(()) };
        // Collapse bursts: applications often raise several events per track.
        let mut batch = vec![first];
        if matches!(batch[0], MediaCmd::Refresh) {
            std::thread::sleep(Duration::from_millis(30));
        }
        batch.extend(rx.try_iter());
        for c in batch {
            if matches!(c, MediaCmd::Stop) {
                for (s, t) in watched.drain(..) {
                    let _ = s.RemoveMediaPropertiesChanged(t[0]);
                    let _ = s.RemovePlaybackInfoChanged(t[1]);
                    let _ = s.RemoveTimelinePropertiesChanged(t[2]);
                }
                return Ok(());
            }
            let cur = chosen
                .as_ref()
                .and_then(|id| watched.iter().map(|w| &w.0).find(|s| s.SourceAppUserModelId().is_ok_and(|i| i == *id.as_str())))
                .cloned()
                .or_else(|| {
                    let playing = watched.iter().map(|w| &w.0).find(|s| playing(s));
                    m.GetCurrentSession().ok().filter(playing_ref).or(playing.cloned()).or(m.GetCurrentSession().ok())
                });
            let r = match (c, cur) {
                (MediaCmd::Refresh, _) => { dirty = true; Ok(true) }
                (MediaCmd::Visualize(v), _) => { visual = v; meter = None; Ok(true) }
                (MediaCmd::Select(id), _) => { chosen = Some(id); dirty = true; Ok(true) }
                (MediaCmd::Stop, _) | (_, None) => Ok(true),
                (MediaCmd::Toggle, Some(s)) => s.TryTogglePlayPauseAsync().and_then(|o| o.join()),
                (MediaCmd::Next, Some(s)) => s.TrySkipNextAsync().and_then(|o| o.join()),
                (MediaCmd::Prev, Some(s)) => s.TrySkipPreviousAsync().and_then(|o| o.join()),
                (MediaCmd::Seek(t), Some(s)) => s.TryChangePlaybackPositionAsync((t * 1e7) as i64).and_then(|o| o.join()),
            };
            if !matches!(r, Ok(true)) {
                log("media", "the player declined a command");
            }
        }
    }
}

fn playing(s: &Sess) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == Status::Playing)
}
fn playing_ref(s: &Sess) -> bool {
    playing(s)
}

fn open_meter() -> Result<IAudioMeterInformation> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn read(s: &Sess, art: &mut HashMap<String, (String, Option<crate::gfx::Img>)>) -> Result<Session> {
    let id = s.SourceAppUserModelId()?.to_string();
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let c = info.Controls()?;
    let t = s.GetTimelineProperties()?;
    let (title, artist) = (p.Title()?.to_string(), p.Artist()?.to_string());
    let key = format!("{title}\n{artist}");
    let image = match art.get(&id) {
        Some((k, i)) if *k == key && i.is_some() => i.clone(),
        _ => {
            let i = p.Thumbnail().ok().and_then(|t| thumbnail(&t).ok());
            art.insert(id.clone(), (key, i.clone()));
            i
        }
    };
    let secs = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 1e7;
    let start = secs(t.StartTime()?);
    // LastUpdatedTime counts 100 ns from 1601.
    let at = (t.LastUpdatedTime()?.UniversalTime / 10_000 - 11_644_473_600_000).max(0) as u64;
    Ok(Session {
        app: shell::app_display_name(&id),
        id,
        title,
        artist,
        art: image,
        playing: info.PlaybackStatus()? == Status::Playing,
        can_play: c.IsPlayPauseToggleEnabled()? || c.IsPlayEnabled()? || c.IsPauseEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_next: c.IsNextEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()?,
        pos: secs(t.Position()?) - start,
        len: secs(t.EndTime()?) - start,
        at: if at == 0 { unix() } else { at },
        rate: info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0),
    })
}

fn thumbnail(t: &IRandomAccessStreamReference) -> Result<crate::gfx::Img> {
    let s = t.OpenReadAsync()?.join()?;
    if s.Size()? > 16 << 20 {
        return Err(E_BOUNDS_ERR.into());
    }
    let st: IStream = unsafe { CreateStreamOverRandomAccessStream(&s)? };
    shell::decode_stream(&st, 160)
}
const E_BOUNDS_ERR: HRESULT = windows::Win32::Foundation::E_BOUNDS;
