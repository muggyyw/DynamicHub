//! Plays the hub's own short sounds.
use crate::win::log;
use hub_core::sound::{wav, Sound};
use std::sync::Mutex;
use windows::{core::PCWSTR, Win32::Media::Audio::*};

/// Windows reads this memory while the sound plays, so it stays alive here.
static NOW: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn play(s: Sound, volume: f32) {
    let Ok(mut buf) = NOW.lock() else { return };
    stop();
    let Some(b) = wav(s, volume) else { return };
    *buf = b;
    let ok = unsafe { PlaySoundW(PCWSTR(buf.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) }.as_bool();
    log("sound", if ok { "played" } else { "could not be played" });
}

pub fn stop() {
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
}
