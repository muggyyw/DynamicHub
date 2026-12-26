//! Shell services: icons, installed applications, launching, dialogs, image decoding,
//! encryption and processes.
use crate::model::Event;
use crate::{gfx::{Image, Img}, model::*, win::*};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{mpsc::*, Mutex, OnceLock}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        Security::Cryptography::*,
        Storage::FileSystem::*,
        System::{Com::*, Threading::*},
        UI::{Shell::{Common::*, *}, WindowsAndMessaging::*},
    },
};

// ----- images -----

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Decodes at reduced size; the full-size picture is never held in memory.
pub fn decode_stream(s: &IStream, max: u32) -> Result<Img> {
    unsafe {
        let f = wic()?;
        let d = f.CreateDecoderFromStream(s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        scaled(&f, &d.GetFrame(0)?.cast()?, max)
    }
}

unsafe fn scaled(f: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<Img> {
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    if w == 0 || h == 0 {
        return Err(E_INVALIDARG.into());
    }
    let k = (max as f32 / w.max(h) as f32).min(1.0);
    let (nw, nh) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
    let sc = f.CreateBitmapScaler()?;
    sc.Initialize(src, nw, nh, WICBitmapInterpolationModeFant)?;
    let c = f.CreateFormatConverter()?;
    c.Initialize(&sc, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut px = vec![0u8; (nw * nh * 4) as usize];
    c.CopyPixels(std::ptr::null(), nw * 4, &mut px)?;
    Ok(Image::new(nw, nh, px))
}

/// Thumbnail of a packed device-independent bitmap from the clipboard.
pub fn dib_thumbnail(dib: &[u8], max: u32) -> Option<(u32, u32, Img)> {
    let (w, h, off) = dib_info(dib)?;
    // A BMP file is the same data behind a 14-byte header.
    let mut bmp = Vec::with_capacity(dib.len() + 14);
    bmp.extend(b"BM");
    bmp.extend((dib.len() as u32 + 14).to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend((off as u32 + 14).to_le_bytes());
    bmp.extend(dib);
    let s = unsafe { SHCreateMemStream(Some(&bmp)) }?;
    Some((w, h, decode_stream(&s, max).ok()?))
}

/// Width, height and pixel offset, or `None` for anything malformed.
fn dib_info(b: &[u8]) -> Option<(u32, u32, usize)> {
    let u = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
    let (size, w, h) = (u(0)?, u(4)? as i32, u(8)? as i32);
    let bits = u16::from_le_bytes(b.get(14..16)?.try_into().ok()?);
    let (comp, used) = (u(16)?, u(32)?);
    if !(40..=124).contains(&size) || w <= 0 || h == 0 || w > 32_768 || h.unsigned_abs() > 32_768 || used > 256 {
        return None;
    }
    let masks = if comp == 3 && size == 40 { 12 } else { 0 };
    let colors = if bits <= 8 { if used > 0 { used } else { 1 << bits } } else { used };
    let off = size as usize + masks + colors as usize * 4;
    (off < b.len()).then_some((w as u32, h.unsigned_abs(), off))
}

pub fn hbitmap_image(b: HBITMAP) -> Option<Img> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast()));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        if px.chunks_exact(4).all(|p| p[3] == 0) {
            px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        Some(Image::new(w as u32, h as u32, px))
    }
}

// ----- icons and installed applications -----

pub const APP_PREFIX: &str = r"shell:AppsFolder\";

fn shell_icon(path: &str) -> Option<Img> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let b = f.GetImage(SIZE { cx: 48, cy: 48 }, SIIGBF_ICONONLY).ok()?;
        let i = hbitmap_image(b);
        let _ = DeleteObject(b.into());
        i
    }
}

pub enum Want {
    Icon(String),
    Apps,
}

/// One worker loads icons and the application list on demand.
pub fn start(bus: Bus) -> SyncSender<Want> {
    let (tx, rx) = sync_channel(512);
    spawn("shell", move || {
        while let Ok(w) = rx.recv() {
            match w {
                Want::Icon(k) => {
                    let i = shell_icon(&k);
                    bus.send(Event::Icon(k, i));
                }
                Want::Apps => bus.send(Event::Apps(installed().report("shell", "application list").unwrap_or_default())),
            }
        }
    });
    tx
}

fn installed() -> Result<Vec<AppEntry>> {
    unsafe {
        let f: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let e: IEnumShellItems = f.BindToHandler(None, &BHID_EnumItems)?;
        let mut v = Vec::new();
        loop {
            let mut one = [None];
            if e.Next(&mut one, None).is_err() {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let (Ok(n), Ok(id)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            v.push(AppEntry { name: pwstr(n), id: pwstr(id) });
        }
        v.sort_by_cached_key(|a| hub_core::clipboard::fold(&a.name));
        v.dedup_by(|a, b| a.id == b.id);
        Ok(v)
    }
}

/// Readable name for an application user model id or executable name.
pub fn app_display_name(id: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let c = CACHE.get_or_init(Default::default);
    if let Some(n) = c.lock().ok().and_then(|c| c.get(id).cloned()) {
        return n;
    }
    let n = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(format!("{APP_PREFIX}{id}")), None)
            .and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY))
            .map(pwstr)
            .unwrap_or_else(|_| {
                let s = id.rsplit(['\\', '!']).next().unwrap_or(id);
                s.strip_suffix(".exe").unwrap_or(s).to_owned()
            })
    };
    if let Ok(mut c) = c.lock() {
        if c.len() > 200 {
            c.clear();
        }
        c.insert(id.into(), n.clone());
    }
    n
}

pub fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(from_wide(&b).into())
    }
}

/// Application id of a process that came as a package.
pub fn process_app_id(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut b, mut n) = ([0u16; 256], 256);
        let r = windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId(h, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(h);
        if r.is_ok() { from_wide(&b) } else { String::new() }
    }
}

/// File description from the version resource, else the file name.
pub fn describe(p: &Path) -> String {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    unsafe {
        let w = HSTRING::from(p.as_os_str());
        let n = GetFileVersionInfoSizeW(&w, None);
        let mut b = vec![0u8; n as usize];
        if n == 0 || GetFileVersionInfoW(&w, None, n, b.as_mut_ptr().cast()).is_err() {
            return stem;
        }
        let (mut q, mut len) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr().cast(), w!(r"\VarFileInfo\Translation"), &mut q, &mut len).as_bool() || len < 4 {
            return stem;
        }
        let t = std::slice::from_raw_parts(q.cast::<u16>(), 2);
        let k = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
        if VerQueryValueW(b.as_ptr().cast(), &k, &mut q, &mut len).as_bool() && len > 1 {
            let s = from_wide(std::slice::from_raw_parts(q.cast::<u16>(), len as usize)).trim().to_owned();
            if !s.is_empty() {
                return s;
            }
        }
        stem
    }
}

// ----- launching -----

/// Opens anything the shell can open, off the interface thread. With `track`, the
/// started process appears as an activity until it ends.
pub fn launch(bus: &Bus, target: String, args: String, track: bool, name: String) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let bus = bus.clone();
    std::thread::spawn(move || unsafe {
        // Shell extensions expect an apartment-threaded caller.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let (t, a) = (HSTRING::from(&target), HSTRING::from(&args));
        let dir = Path::new(&target).parent().filter(|p| p.is_dir()).map(|p| HSTRING::from(p.as_os_str())).unwrap_or_default();
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | if track { SEE_MASK_NOCLOSEPROCESS } else { 0 },
            lpFile: PCWSTR(t.as_ptr()),
            lpParameters: PCWSTR(a.as_ptr()),
            lpDirectory: if dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) },
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut i) {
            log("launch", format_args!("failed: 0x{:08X}", e.code().0));
            bus.send(Event::LaunchFailed(name));
        } else if track && !i.hProcess.is_invalid() {
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            bus.send(Event::TaskStarted(Task { id, name, started: unix() }));
            WaitForSingleObject(i.hProcess, INFINITE);
            let mut code = 0;
            let ok = GetExitCodeProcess(i.hProcess, &mut code).is_ok();
            let _ = CloseHandle(i.hProcess);
            bus.send(Event::TaskEnded(id, ok.then_some(code)));
        }
        CoUninitialize();
    });
}

/// Explorer may take its time to open: never on the interface thread.
pub fn reveal(path: String) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let p = ILCreateFromPathW(&HSTRING::from(path));
        if !p.is_null() {
            let _ = SHOpenFolderAndSelectItems(p, None, 0);
            ILFree(Some(p));
        }
        CoUninitialize();
    });
}

// ----- dialogs; these run a modal loop and must be called without borrowing the app -----

pub enum Pick<'a> {
    Folder,
    Files,
    File,
    OpenJson,
    SaveJson(&'a str),
}

pub fn pick(owner: HWND, title: &str, p: Pick) -> Vec<PathBuf> {
    let go = || -> Result<Vec<PathBuf>> {
        unsafe {
            let (name, spec) = (w!("JSON"), w!("*.json"));
            let types = [COMDLG_FILTERSPEC { pszName: name, pszSpec: spec }];
            let title = HSTRING::from(title);
            if let Pick::SaveJson(n) = p {
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)?;
                d.SetTitle(&title)?;
                d.SetFileTypes(&types)?;
                d.SetDefaultExtension(w!("json"))?;
                d.SetFileName(&HSTRING::from(n))?;
                d.Show(Some(owner))?;
                return Ok(vec![pwstr(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?).into()]);
            }
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            d.SetTitle(&title)?;
            let extra = match p {
                Pick::Folder => FOS_PICKFOLDERS,
                Pick::Files => FOS_ALLOWMULTISELECT,
                _ => FOS_FILEMUSTEXIST,
            };
            d.SetOptions(d.GetOptions()? | extra | FOS_FORCEFILESYSTEM)?;
            if matches!(p, Pick::OpenJson) {
                d.SetFileTypes(&types)?;
            }
            d.Show(Some(owner))?;
            let r = d.GetResults()?;
            (0..r.GetCount()?).map(|i| Ok(pwstr(r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?).into())).collect()
        }
    };
    go().unwrap_or_default()
}

// ----- encryption bound to the Windows account -----

pub fn protect(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, |i, o| unsafe { CryptProtectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })
}
pub fn unprotect(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, |i, o| unsafe { CryptUnprotectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })
}
fn crypt(b: &[u8], f: impl Fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> Result<()>) -> Option<Vec<u8>> {
    let i = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let mut o = CRYPT_INTEGER_BLOB::default();
    f(&i, &mut o).report("crypto", "data protection")?;
    unsafe {
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(o.pbData.cast())));
        Some(v)
    }
}
