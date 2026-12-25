# Architecture

```
crates/core   hub-core: platform-neutral logic, no Windows calls, fully unit-tested
crates/app    DynamicHub.exe: windows, drawing, input, accessibility, integrations
assets        logo, icons, installer artwork and branding
installer     NSIS script (per-user)
packaging     optional MSIX package (needed for notification access)
tests/windows end-to-end check on a real desktop
scripts       generators for icons and image assets
```

## Why these technologies

| Choice | Reason | Rejected |
|---|---|---|
| Rust + `windows` crate | One small native executable, no runtime to install or keep in memory | Electron/WebView2 (memory), WinUI 3 (runtime dependency, slow start, weak per-pixel transparent windows), C++ (more memory-safety risk) |
| Direct2D/DirectWrite into a memory bitmap + `UpdateLayeredWindow` | Exact per-pixel transparency: Windows itself passes clicks through transparent pixels. No GPU device or swap chain is kept while nothing moves | DirectComposition (needs manual hit testing, keeps a D3D device alive) |
| Immediate-mode toolkit of about 700 lines | One list of nodes drives mouse, keyboard and UI Automation, so they cannot disagree | A general UI framework |
| NSIS, per user | No administrator rights, small, silent mode, upgrades | WiX (administrator-oriented). MSIX exists as an option because notification access requires package identity, but it must be signed |

## Flow

```
integration threads ──Event──▶ Bus ──WM_BUS──▶ App (interface thread) ──▶ Model
        ▲                                          │                        │
        └────────────── bounded channels ◀── Cmd ──┘◀── panels / settings ──┘
```

- **One thread owns the interface and all state.** Integrations never touch it; they
  send `Event`s through a bounded queue and receive commands through bounded channels.
- `model.rs` holds everything the interface shows. `panels.rs` and `settings.rs` read it
  and queue `Cmd`s; `app.rs` executes them. Code that runs a modal loop (menus, dialogs,
  drag and drop) runs after the application borrow is released.
- `HubMachine` (core) decides the state from facts: hidden, fullscreen, dragging,
  notification, open panel, activities, do not disturb. States are derived, never set, so
  a notification cannot replace an activity permanently.
- `ActivityManager` (core) orders activities by priority, expires temporary ones and
  holds the current one briefly to avoid flicker.

## Nothing runs while nothing changes

The loop sleeps in `WaitMessage`. Media, audio, clipboard, power, theme, display and
foreground changes arrive as events. One timer is armed for the next known deadline
(clock minute, timer end, expiry). System values are sampled and the level meter is read
only while they are on screen. Notifications in the unpackaged version are the one
exception: Windows sends no change event there, so an *enabled and allowed* listener is
read every three seconds.

## Animation

`Spring` is a critically damped spring solved in closed form: retargeting keeps position
and velocity, so every animation can be interrupted or reversed at any moment. Frames are
paced to the refresh rate of the display the capsule is on and stop when every spring has settled.

## Storage

One storage thread (`disk.rs`) writes in order, so a slow disk never holds up a frame; closing
the program waits for it.

`%LOCALAPPDATA%\DynamicHub`: settings, timers, reminders, shelf (opt-in), unfinished
transfers, clipboard history (opt-in, DPAPI-encrypted) and a size-limited log. Files are
replaced atomically; a damaged file is set aside and the previous copy or defaults are
used. `config.rs` carries a schema number and migrates older versions.

## Branding

Names live in `crates/core/src/brand.rs` and `assets/brand.nsh` (a test keeps them equal);
the logo in `assets/logo.svg` (`scripts/assets.py` regenerates icons).
