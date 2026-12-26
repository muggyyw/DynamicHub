#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(unused))]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod discord;
#[cfg(windows)]
mod disk;
#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod jobs;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod model;
#[cfg(windows)]
mod notif;
#[cfg(windows)]
mod panels;
#[cfg(windows)]
mod quiet;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        win::log("app", format_args!("could not start: 0x{:08X}", e.code().0));
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This program runs on Windows only.");
}
