//! File work in order, away from the interface: saving flushes to the disk, and a slow
//! disk must not make the hub stutter.
use crate::win::{log, spawn};
use hub_core::store;
use serde::Serialize;
use std::{path::PathBuf, sync::{mpsc::*, OnceLock}, time::Duration};

type Work = Box<dyn FnOnce() + Send>;

fn queue() -> &'static Sender<Work> {
    static Q: OnceLock<Sender<Work>> = OnceLock::new();
    Q.get_or_init(|| {
        let (tx, rx) = channel::<Work>();
        spawn("storage", move || rx.into_iter().for_each(|w| w()));
        tx
    })
}

/// Runs after everything handed over before.
pub fn later(f: impl FnOnce() + Send + 'static) {
    let _ = queue().send(Box::new(f));
}

/// Takes the value as it is now and writes it.
pub fn save<T: Serialize>(path: PathBuf, what: &'static str, v: &T) {
    match serde_json::to_vec_pretty(v) {
        Ok(b) => later(move || {
            if let Err(e) = store::write_atomic(&path, &b) {
                log("storage", format_args!("{what} could not be saved: {}", e.kind()));
            }
        }),
        Err(_) => log("storage", format_args!("{what} could not be saved")),
    }
}

/// Waits until everything handed over so far is on the disk.
pub fn flush() {
    let (tx, rx) = sync_channel(1);
    later(move || {
        let _ = tx.send(());
    });
    if rx.recv_timeout(Duration::from_secs(5)).is_err() {
        log("storage", "the disk did not answer in time");
    }
}
