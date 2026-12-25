//! Clipboard access and encrypted history files.
use crate::{disk, shell, win::*};
use hub_core::{clipboard::*, store};
use std::{fs, path::PathBuf, sync::Mutex};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{DataExchange::*, Memory::*, Ole::*},
        UI::{Shell::*, WindowsAndMessaging::GetWindowThreadProcessId},
    },
};

struct Clip;
impl Clip {
    fn open(h: HWND) -> Option<Self> {
        // Another program may hold the clipboard for a moment.
        (0..6).find_map(|i| unsafe {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            OpenClipboard(Some(h)).ok().map(|_| Clip)
        })
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn bytes(fmt: u32, max: usize) -> Option<Vec<u8>> {
    unsafe {
        let g = HGLOBAL(GetClipboardData(fmt).ok()?.0);
        let n = GlobalSize(g);
        if n == 0 || n > max {
            return None;
        }
        let p = GlobalLock(g);
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}

pub struct Captured {
    pub content: Content,
    pub app: Option<String>,
    pub image: Option<(Vec<u8>, crate::gfx::Img)>,
}

/// Reads the clipboard on its own thread: a source that answers slowly must not
/// stall the interface. The pause lets the source finish writing, because holding
/// the clipboard open meanwhile would make *its* copy fail.
pub fn capture_later(bus: Bus, h: isize, images: bool, excluded: Vec<String>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WAITING: AtomicBool = AtomicBool::new(false);
    if WAITING.swap(true, Ordering::AcqRel) {
        return;
    }
    spawn("clipboard", move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        // Changes from here on start a new reading.
        WAITING.store(false, Ordering::Release);
        if let Some(c) = capture(HWND(h as _), images, &excluded) {
            bus.send(crate::model::Event::Clip(c));
        }
    });
}

/// Reads the current clipboard unless its owner asked not to be recorded.
fn capture(h: HWND, images: bool, excluded: &[String]) -> Option<Captured> {
    let app = unsafe {
        let o = GetClipboardOwner().ok();
        // Our own writes are already in the history.
        if o == Some(h) {
            return None;
        }
        o.and_then(|o| {
            let mut pid = 0;
            GetWindowThreadProcessId(o, Some(&mut pid));
            shell::process_path(pid)?.file_name().map(|n| n.to_string_lossy().into_owned())
        })
    };
    if is_excluded(app.as_deref(), excluded) {
        return None;
    }
    let _c = Clip::open(HWND::default())?;
    unsafe {
        for f in SENSITIVE_FORMATS {
            let id = RegisterClipboardFormatW(&HSTRING::from(f));
            if IsClipboardFormatAvailable(id).is_ok() {
                // This one is a flag: only the value zero forbids recording.
                let allowed = f == "CanIncludeInClipboardHistory"
                    && bytes(id, 64).is_some_and(|b| b.iter().take(4).any(|&x| x != 0));
                if !allowed {
                    return None;
                }
            }
        }
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
            let d = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
            return Some(Captured { content: Content::Files(drop_paths(d)), app, image: None });
        }
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            let b = bytes(CF_UNICODETEXT.0 as u32, MAX_TEXT_BYTES * 2 + 2)?;
            let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            return Some(Captured { content: Content::Text(from_wide(&w)), app, image: None });
        }
        if images && IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
            let b = bytes(CF_DIB.0 as u32, MAX_IMAGE_BYTES)?;
            let (w, h, t) = shell::dib_thumbnail(&b, 96)?;
            let content = Content::Image { w, h, bytes: b.len(), hash: hash(&b) };
            return Some(Captured { content, app, image: Some((b, t)) });
        }
    }
    None
}

pub fn drop_paths(d: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(d, u32::MAX, None).min(1000))
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                DragQueryFileW(d, i, Some(&mut b));
                from_wide(&b)
            })
            .collect()
    }
}

fn set(fmt: u32, b: &[u8]) -> Result<()> {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, b.len())?;
        let p = GlobalLock(g);
        if p.is_null() {
            let _ = GlobalFree(Some(g));
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(b.as_ptr(), p.cast(), b.len());
        let _ = GlobalUnlock(g);
        if let Err(e) = SetClipboardData(fmt, Some(HANDLE(g.0))) {
            let _ = GlobalFree(Some(g));
            return Err(e);
        }
        Ok(())
    }
}

/// `CF_HDROP` payload: header plus a double-NUL-terminated list.
pub fn hdrop(paths: &[String]) -> Vec<u8> {
    let d = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut b = unsafe { std::slice::from_raw_parts((&raw const d).cast::<u8>(), size_of::<DROPFILES>()) }.to_vec();
    for p in paths {
        b.extend(p.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    b.extend([0, 0]);
    b
}

pub fn read_text(h: HWND) -> Option<String> {
    let _c = Clip::open(h)?;
    let b = bytes(CF_UNICODETEXT.0 as u32, 65_536)?;
    Some(from_wide(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()))
}

pub fn write(h: HWND, c: &Content, id: u64) -> bool {
    let data = match c {
        Content::Text(t) => (CF_UNICODETEXT, t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()),
        Content::Files(f) => (CF_HDROP, hdrop(f)),
        Content::Image { .. } => match load_image(id).or_else(|| {
            // Copied a moment ago: it may still be on its way to the disk.
            disk::flush();
            load_image(id)
        }) {
            Some(b) => (CF_DIB, b),
            None => return false,
        },
    };
    let Some(_c) = Clip::open(h) else { return false };
    unsafe { EmptyClipboard() }.and_then(|_| set(data.0 .0 as u32, &data.1)).report("clipboard", "write").is_some()
}

// ----- encrypted storage -----

fn index() -> PathBuf {
    file("clipboard.dat")
}
fn image_path(id: u64) -> PathBuf {
    file("clips").join(format!("{id}.dat"))
}

pub fn load() -> History {
    let (h, r) = store::load_with(&index(), |b| serde_json::from_slice(&shell::unprotect(b)?).ok());
    if matches!(r, store::Loaded::Recovered | store::Loaded::Reset) {
        log("clipboard", format_args!("history file was damaged: {r:?}"));
    }
    h
}
/// The newest history that is not written yet, and how many times to write it.
static NEXT: Mutex<Option<(History, u8)>> = Mutex::new(None);

fn put(h: &History, times: u8) {
    let Ok(mut n) = NEXT.lock() else { return };
    let waiting = n.take();
    let times = times.max(waiting.as_ref().map_or(0, |w| w.1));
    *n = Some((h.clone(), times));
    // Work that is already queued picks up the newer one.
    if waiting.is_none() {
        disk::later(|| {
            let Some((h, times)) = NEXT.lock().ok().and_then(|mut n| n.take()) else { return };
            let Some(b) = serde_json::to_vec(&h).ok().and_then(|b| shell::protect(&b)) else { return };
            for _ in 0..times {
                if store::write_atomic(&index(), &b).is_err() {
                    log("clipboard", "history could not be saved");
                }
            }
        });
    }
}
pub fn save(h: &History) {
    put(h, 1);
}
pub fn save_image(id: u64, dib: Vec<u8>) {
    let p = image_path(id);
    disk::later(move || {
        let ok = shell::protect(&dib).is_some_and(|b| {
            p.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) && fs::write(&p, b).is_ok()
        });
        if !ok {
            log("clipboard", "picture could not be saved");
        }
    });
}
fn load_image(id: u64) -> Option<Vec<u8>> {
    shell::unprotect(&fs::read(image_path(id)).ok()?)
}
pub fn thumbnail(id: u64) -> Option<crate::gfx::Img> {
    shell::dib_thumbnail(&load_image(id)?, 96).map(|t| t.2)
}
pub fn delete_image(id: u64) {
    disk::later(move || drop(fs::remove_file(image_path(id))));
}
/// Deletes everything, including backups and orphaned pictures.
pub fn wipe() {
    if let Ok(mut n) = NEXT.lock() {
        *n = None;
    }
    disk::later(|| {
        store::remove(&index());
        let _ = fs::remove_dir_all(file("clips"));
    });
}
/// Rewrites the backup too, so removed entries do not survive in it.
pub fn save_after_delete(h: &History) {
    put(h, 2);
}
