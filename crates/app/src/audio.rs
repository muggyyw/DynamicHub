//! Endpoint volume, application volumes and device changes through Core Audio.
//! Switching the default device has no public Windows API, so the interface opens
//! the Windows sound page for that instead of relying on undocumented interfaces.
use crate::model::Event;
use crate::{model::*, shell, win::*};
use hub_core::mixer::Owner;
use std::{sync::mpsc::*, time::Duration};
use windows::{
    core::*,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::*,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};

enum Msg {
    Cmd(AudioCmd),
    Change(AudioChange),
    /// Default device or device list changed: rebuild everything.
    Rebuild,
    Stop,
}

/// Marks our own changes so they do not trigger the volume indicator.
const OURS: GUID = GUID::from_u128(0x5a9e7c1e_3f0b_4b57_9a7e_6b1f5f0c2d11);

#[derive(Clone)]
struct Tx(SyncSender<Msg>);
impl Tx {
    fn ping(&self, m: Msg) {
        // Callbacks must never block; a full queue already implies a refresh.
        let _ = self.0.try_send(m);
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume(Tx, AudioChange);
impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, d: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let ours = unsafe { d.as_ref() }.is_some_and(|d| d.guidEventContext == OURS);
        self.0.ping(Msg::Change(if ours { AudioChange::None } else { self.1 }));
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice(Tx);
impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { self.0.ping(Msg::Rebuild); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { self.0.ping(Msg::Rebuild); Ok(()) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if role == eMultimedia || role == eCommunications { self.0.ping(Msg::Rebuild); }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

#[implement(IAudioSessionNotification)]
struct OnSession(Tx);
impl IAudioSessionNotification_Impl for OnSession_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> { self.0.ping(Msg::Change(AudioChange::None)); Ok(()) }
}

#[implement(IAudioSessionEvents)]
struct OnApp(Tx);
impl IAudioSessionEvents_Impl for OnApp_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> { self.0.ping(Msg::Change(AudioChange::None)); Ok(()) }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> { self.0.ping(Msg::Change(AudioChange::None)); Ok(()) }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> { self.0.ping(Msg::Change(AudioChange::None)); Ok(()) }
}

pub struct Handle(SyncSender<Msg>);
impl Handle {
    pub fn send(&self, c: AudioCmd) {
        let _ = self.0.try_send(Msg::Cmd(c));
    }
    pub fn stop(&self) {
        let _ = self.0.try_send(Msg::Stop);
    }
}

pub fn start(bus: Bus) -> Handle {
    let (tx, rx) = sync_channel(128);
    let t = Tx(tx.clone());
    spawn("audio", move || {
        // Right after signing in the sound service may not be up yet.
        let mut patience = Patience::default();
        while let Err(e) = run(&bus, &rx, t.clone()) {
            if patience.first() {
                log("audio", format_args!("service unavailable: 0x{:08X}", e.code().0));
            }
            if !patience.wait(&rx, |m| !matches!(m, Msg::Stop)) {
                return;
            }
        }
    });
    Handle(tx)
}

struct App {
    key: String,
    name: String,
    owner: Owner,
    vol: ISimpleAudioVolume,
    ctl: IAudioSessionControl2,
    ev: IAudioSessionEvents,
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = unsafe { self.ctl.UnregisterAudioSessionNotification(&self.ev) };
    }
}

struct Live {
    out: Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    inp: Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    mgr: Option<(IAudioSessionManager2, IAudioSessionNotification)>,
    outputs: Vec<String>,
    inputs: Vec<String>,
}
impl Drop for Live {
    fn drop(&mut self) {
        unsafe {
            for (_, v, c) in self.out.iter().chain(&self.inp) {
                let _ = v.UnregisterControlChangeNotify(c);
            }
            if let Some((m, n)) = &self.mgr {
                let _ = m.UnregisterSessionNotification(n);
            }
        }
    }
}

fn name(d: &IMMDevice) -> String {
    unsafe {
        let Ok(p) = d.OpenPropertyStore(STGM_READ) else { return String::new() };
        p.GetValue(&PKEY_Device_FriendlyName).map(|v| v.to_string()).unwrap_or_default()
    }
}

fn names(e: &IMMDeviceEnumerator, f: EDataFlow) -> Vec<String> {
    unsafe {
        let Ok(c) = e.EnumAudioEndpoints(f, DEVICE_STATE_ACTIVE) else { return vec![] };
        (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).map(|d| name(&d)).collect()
    }
}

fn open(e: &IMMDeviceEnumerator, tx: &Tx) -> Live {
    let ep = |flow, role, ch| -> Option<_> {
        unsafe {
            let d = e.GetDefaultAudioEndpoint(flow, role).ok()?;
            let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).ok()?;
            let cb: IAudioEndpointVolumeCallback = OnVolume(tx.clone(), ch).into();
            v.RegisterControlChangeNotify(&cb).ok()?;
            Some((name(&d), v, cb))
        }
    };
    let mgr = (|| unsafe {
        let m: IAudioSessionManager2 = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        let n: IAudioSessionNotification = OnSession(tx.clone()).into();
        m.RegisterSessionNotification(&n).ok()?;
        // Required once before Windows starts reporting new sessions.
        let _ = m.GetSessionEnumerator();
        Some((m, n))
    })();
    Live {
        out: ep(eRender, eMultimedia, AudioChange::Volume),
        inp: ep(eCapture, eCommunications, AudioChange::Mic),
        mgr,
        outputs: names(e, eRender),
        inputs: names(e, eCapture),
    }
}

fn sessions(l: &Live, tx: &Tx, old: &mut Vec<App>) {
    let Some((m, _)) = &l.mgr else { return old.clear() };
    let mut found = Vec::new();
    unsafe {
        let Ok(en) = m.GetSessionEnumerator() else { return };
        for i in 0..en.GetCount().unwrap_or(0) {
            let Ok(ctl) = en.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if ctl.GetState().map_or(true, |s| s == AudioSessionStateExpired) {
                continue;
            }
            let Ok(key) = ctl.GetSessionInstanceIdentifier().map(pwstr) else { continue };
            if let Some(i) = old.iter().position(|a| a.key == key) {
                found.push(old.remove(i));
                continue;
            }
            let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else { continue };
            let ev: IAudioSessionEvents = OnApp(tx.clone()).into();
            if ctl.RegisterAudioSessionNotification(&ev).is_err() {
                continue;
            }
            let system = ctl.IsSystemSoundsSession() == S_OK;
            let (name, owner) = if system { Default::default() } else { process(ctl.GetProcessId().unwrap_or(0)) };
            found.push(App { key, name, owner, vol, ctl, ev });
        }
    }
    *old = found;
}

/// Friendly name of a process, which is its file description or file name, and what
/// ties it to the media it plays.
fn process(pid: u32) -> (String, Owner) {
    let Some(p) = shell::process_path(pid) else { return (format!("#{pid}"), Owner::default()) };
    let exe = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    (shell::describe(&p), Owner { exe, id: shell::process_app_id(pid) })
}

fn snapshot(l: &Live, apps: &[App]) -> Audio {
    let ep = |e: &Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>| {
        let (n, v, _) = e.as_ref()?;
        unsafe {
            Some(Endpoint { name: n.clone(), volume: v.GetMasterVolumeLevelScalar().ok()?, muted: v.GetMute().ok()?.as_bool() })
        }
    };
    Audio {
        output: ep(&l.out),
        input: ep(&l.inp),
        outputs: l.outputs.clone(),
        inputs: l.inputs.clone(),
        apps: apps
            .iter()
            .filter_map(|a| unsafe {
                Some(AppVolume {
                    key: a.key.clone(),
                    name: a.name.clone(),
                    owner: a.owner.clone(),
                    volume: a.vol.GetMasterVolume().ok()?,
                    muted: a.vol.GetMute().ok()?.as_bool(),
                })
            })
            .collect(),
    }
}

fn run(bus: &Bus, rx: &Receiver<Msg>, tx: Tx) -> Result<()> {
    let e: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let dev: IMMNotificationClient = OnDevice(tx.clone()).into();
    unsafe { e.RegisterEndpointNotificationCallback(&dev)? };
    let mut live = open(&e, &tx);
    let mut apps = Vec::new();
    sessions(&live, &tx, &mut apps);
    let mut last = snapshot(&live, &apps);
    bus.send(Event::Audio(last.clone(), AudioChange::None));
    'live: while let Ok(first) = rx.recv() {
        let mut change = AudioChange::None;
        let mut rebuild = false;
        let mut batch = vec![first];
        if !matches!(batch[0], Msg::Cmd(_)) {
            std::thread::sleep(Duration::from_millis(15));
        }
        batch.extend(rx.try_iter());
        for m in batch {
            match m {
                Msg::Cmd(c) => {
                    if command(&live, &apps, c).is_err() {
                        log("audio", "a volume command was refused");
                    }
                }
                Msg::Change(AudioChange::None) => {}
                Msg::Change(c) => change = c,
                Msg::Rebuild => rebuild = true,
                Msg::Stop => break 'live,
            }
        }
        if rebuild {
            // Device changes arrive as a burst while Windows settles.
            std::thread::sleep(Duration::from_millis(200));
            while let Ok(m) = rx.try_recv() {
                if let Msg::Cmd(c) = m {
                    let _ = command(&live, &apps, c);
                }
            }
            apps.clear();
            live = open(&e, &tx);
        }
        sessions(&live, &tx, &mut apps);
        let s = snapshot(&live, &apps);
        let id = |e: &Option<Endpoint>| e.as_ref().map(|e| e.name.clone());
        if id(&s.output) != id(&last.output) {
            change = AudioChange::Device;
        } else if change == AudioChange::Volume && s.output == last.output || change == AudioChange::Mic && s.input == last.input {
            change = AudioChange::None;
        }
        if s != last || change != AudioChange::None {
            last = s.clone();
            bus.send(Event::Audio(s, change));
        }
    }
    let _ = unsafe { e.UnregisterEndpointNotificationCallback(&dev) };
    Ok(())
}

fn command(l: &Live, apps: &[App], c: AudioCmd) -> Result<()> {
    let app = |k: &str| apps.iter().find(|a| a.key == k).map(|a| &a.vol);
    unsafe {
        match c {
            AudioCmd::Volume(v) => l.out.as_ref().map(|e| e.1.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), &OURS)),
            AudioCmd::Mute(m) => l.out.as_ref().map(|e| e.1.SetMute(m, &OURS)),
            AudioCmd::MicVolume(v) => l.inp.as_ref().map(|e| e.1.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), &OURS)),
            AudioCmd::MicMute(m) => l.inp.as_ref().map(|e| e.1.SetMute(m, &OURS)),
            AudioCmd::AppVolume(k, v) => app(&k).map(|a| a.SetMasterVolume(v.clamp(0.0, 1.0), &OURS)),
            AudioCmd::AppMute(k, m) => app(&k).map(|a| a.SetMute(m, &OURS)),
        }
        .unwrap_or(Ok(()))
    }
}

