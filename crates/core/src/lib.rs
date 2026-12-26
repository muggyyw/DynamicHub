//! Platform-independent logic. Nothing in this crate calls the operating system
//! beyond `std::fs`, so every rule here is unit-testable on any host.
pub mod arc;
pub mod activity;
pub mod anim;
pub mod brand;
pub mod clipboard;
pub mod config;
pub mod datetime;
pub mod discord;
pub mod format;
pub mod hotkey;
pub mod i18n;
pub mod machine;
pub mod mixer;
pub mod position;
pub mod reminders;
pub mod shelf;
pub mod sound;
pub mod store;
pub mod theme;
pub mod timers;
pub mod transfer;
pub mod widgets;
