//! Battery, power plans, display brightness and on-demand performance sampling.
use crate::model::Event;
use crate::{model::*, win::*};
use std::{sync::mpsc::*, time::{Duration, Instant}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        NetworkManagement::IpHelper::*,
        System::{Com::*, Performance::*, Power::*, SystemInformation::*, Threading::GetSystemTimes, Variant::*, Wmi::*},
    },
};

pub fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // Flag 128: no system battery. 255: unknown.
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery {
        level: s.BatteryLifePercent as f32 / 100.0,
        plugged: s.ACLineStatus == 1,
        charging: s.BatteryFlag & 8 != 0 && s.BatteryFlag != 255,
        saver: s.SystemStatusFlag == 1,
        secs_left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
    })
}

pub enum Msg {
    /// Sample every so many milliseconds; `None` stops completely.
    Sample(Option<u32>),
    Power,
    Brightness(u8),
    Scheme(u128),
}

pub fn start(bus: Bus) -> SyncSender<Msg> {
    let (tx, rx) = sync_channel(64);
    spawn("system", move || run(&bus, &rx));
    tx
}

fn run(bus: &Bus, rx: &Receiver<Msg>) {
    let mut every: Option<Duration> = None;
    let mut sampler: Option<Sampler> = None;
    let mut wmi: Option<IWbemServices> = None;
    loop {
        let m = match every {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(d) => rx.recv_timeout(d),
        };
        match m {
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Sample(ms)) => {
                every = ms.map(|m| Duration::from_millis(m as u64));
                if every.is_none() {
                    sampler = None;
                    continue;
                }
                if sampler.is_none() {
                    sampler = Some(Sampler::new());
                    // Rates need two readings; keep the first wait short.
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            Ok(Msg::Power) => {
                if wmi.is_none() {
                    wmi = connect().ok();
                }
                bus.send(Event::Power(power(&wmi)));
                continue;
            }
            Ok(Msg::Brightness(mut v)) => {
                // Dragging produces many values; only the newest matters.
                let mut rest = Vec::new();
                for m in rx.try_iter() {
                    match m {
                        Msg::Brightness(n) => v = n,
                        o => rest.push(o),
                    }
                }
                if let Some(w) = &wmi {
                    set_brightness(w, v).report("system", "brightness");
                }
                for m in rest {
                    if let Msg::Sample(ms) = m {
                        every = ms.map(|m| Duration::from_millis(m as u64));
                    }
                }
                continue;
            }
            Ok(Msg::Scheme(g)) => {
                if unsafe { PowerSetActiveScheme(None, Some(&GUID::from_u128(g))) }.is_err() {
                    log("system", "power plan was refused");
                }
                bus.send(Event::Power(power(&wmi)));
                continue;
            }
        }
        if let Some(s) = &mut sampler {
            bus.send(Event::Sample(s.read()));
        }
    }
}

fn power(wmi: &Option<IWbemServices>) -> Power {
    let mut p = Power { brightness: wmi.as_ref().and_then(|w| brightness(w).ok()), ..Default::default() };
    unsafe {
        for i in 0..32 {
            let (mut g, mut n) = (GUID::zeroed(), 16);
            if PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some((&raw mut g).cast()), &mut n).is_err() {
                break;
            }
            let (mut b, mut n) = ([0u16; 128], 256);
            if PowerReadFriendlyName(None, Some(&g), None, None, Some(b.as_mut_ptr().cast()), &mut n).is_ok() {
                p.schemes.push((g.to_u128(), from_wide(&b)));
            }
        }
        let mut a = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut a).is_ok() && !a.is_null() {
            p.active = Some((*a).to_u128());
            LocalFree(Some(HLOCAL(a.cast())));
        }
    }
    p
}

// ----- brightness: WMI is the documented interface for built-in displays -----

fn connect() -> Result<IWbemServices> {
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let s = l.ConnectServer(&BSTR::from(r"ROOT\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), WBEM_FLAG_CONNECT_USE_MAX_WAIT.0, &BSTR::new(), None)?;
        // RPC_C_AUTHN_WINNT = 10, RPC_C_AUTHZ_NONE = 0
        CoSetProxyBlanket(&s, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(s)
    }
}

unsafe fn first(w: &IWbemServices, q: &str) -> Result<IWbemClassObject> {
    let e = w.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
    let (mut o, mut n) = ([None], 0);
    e.Next(3000, &mut o, &mut n).ok()?;
    o[0].take().ok_or_else(|| E_FAIL.into())
}

fn brightness(w: &IWbemServices) -> Result<u8> {
    unsafe {
        let o = first(w, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
        let mut v = VARIANT::default();
        o.Get(w!("CurrentBrightness"), 0, &mut v, None, None)?;
        Ok(VariantToUInt32(&v)?.min(100) as u8)
    }
}

fn set_brightness(w: &IWbemServices, v: u8) -> Result<()> {
    unsafe {
        let o = first(w, "SELECT __PATH FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let mut path = VARIANT::default();
        o.Get(w!("__PATH"), 0, &mut path, None, None)?;
        let path = BSTR::try_from(&path)?;
        let mut class = None;
        w.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None)?;
        let mut sig = None;
        class.ok_or(E_FAIL)?.GetMethod(w!("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut())?;
        let i = sig.ok_or(E_FAIL)?.SpawnInstance(0)?;
        i.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        i.Put(w!("Brightness"), 0, &VARIANT::from(v), 0)?;
        w.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &i, None, None)
    }
}

// ----- sampling -----

struct Sampler {
    query: PDH_HQUERY,
    gpu: Option<PDH_HCOUNTER>,
    disk: Option<PDH_HCOUNTER>,
    cpu: (u64, u64),
    net: (u64, u64, Instant),
}

fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    let q = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (q(i), q(k) + q(u))
}

/// Bytes in and out over physical, connected adapters.
fn net_totals() -> (u64, u64) {
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Bit 0 of the flags marks hardware interfaces; filters repeat their traffic.
        let r = rows
            .iter()
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus.0 == 1)
            .fold((0, 0), |a, r| (a.0 + r.InOctets, a.1 + r.OutOctets));
        FreeMibTable(t.cast());
        r
    }
}

impl Sampler {
    fn new() -> Self {
        unsafe {
            let mut query = PDH_HQUERY::default();
            PdhOpenQueryW(None, 0, &mut query);
            let add = |p: PCWSTR| {
                let mut c = PDH_HCOUNTER::default();
                (PdhAddEnglishCounterW(query, p, 0, &mut c) == 0).then_some(c)
            };
            let gpu = add(w!(r"\GPU Engine(*)\Utilization Percentage"));
            let disk = add(w!(r"\PhysicalDisk(_Total)\Disk Bytes/sec"));
            PdhCollectQueryData(query);
            let n = net_totals();
            Self { query, gpu, disk, cpu: cpu_times(), net: (n.0, n.1, Instant::now()) }
        }
    }

    fn read(&mut self) -> Sample {
        let mut s = Sample::default();
        let c = cpu_times();
        let (idle, total) = (c.0 - self.cpu.0, c.1 - self.cpu.1);
        if total > 0 {
            s.cpu = (1.0 - idle as f32 / total as f32).clamp(0.0, 1.0);
        }
        self.cpu = c;
        let (i, o) = net_totals();
        let dt = self.net.2.elapsed().as_secs_f64().max(0.05);
        s.down = i.saturating_sub(self.net.0) as f64 / dt;
        s.up = o.saturating_sub(self.net.1) as f64 / dt;
        self.net = (i, o, Instant::now());
        unsafe {
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                s.mem_total = m.ullTotalPhys;
                s.mem_used = m.ullTotalPhys - m.ullAvailPhys;
            }
            s.uptime = GetTickCount64() / 1000;
            PdhCollectQueryData(self.query);
            s.disk = self.disk.and_then(|c| {
                let mut v = PDH_FMT_COUNTERVALUE::default();
                (PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, None, &mut v) == 0).then_some(v.Anonymous.doubleValue)
            });
            s.gpu = self.gpu.and_then(gpu_busy);
        }
        s
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Like Task Manager: the busiest engine, summed over all processes using it.
fn gpu_busy(c: PDH_HCOUNTER) -> Option<f32> {
    unsafe {
        let (mut size, mut n) = (0, 0);
        PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None);
        if size == 0 || size > 4 << 20 {
            return None;
        }
        // u64 elements give the alignment the item structure needs.
        let mut b = vec![0u64; (size as usize).div_ceil(8)];
        let p = b.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(p)) != 0 {
            return None;
        }
        let mut engines = std::collections::HashMap::<String, f64>::new();
        for i in std::slice::from_raw_parts(p, n as usize) {
            let name = i.szName.to_string().unwrap_or_default();
            // pid_123_luid_..._engtype_3D: everything after the process id names the engine.
            let engine = name.split_once("_luid_").map_or(name.clone(), |x| x.1.to_owned());
            *engines.entry(engine).or_default() += i.FmtValue.Anonymous.doubleValue;
        }
        engines.values().copied().reduce(f64::max).map(|v| (v / 100.0).clamp(0.0, 1.0) as f32)
    }
}
