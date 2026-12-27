<p align="center"><img src="assets/logo.png" width="96" alt=""></p>

# Dynamic Hub

[Türkçe](README.tr.md)

A small adaptive hub at the top of your Windows screen. It keeps the tab you left open in a
small capsule, grows when something happens, and opens into a full panel with a click.

**[Microsoft Store](https://apps.microsoft.com/detail/9mvfvfsnpvfw)** · **[Installer](../../releases/latest)** · Windows 10 (1809) or newer, 64-bit · free and open source

<p align="center">
  <img src="docs/images/system-capsule.png" width="410" alt="CPU and memory in the capsule">
  <img src="docs/images/notification.png" width="410" alt="A notification">
  <img src="docs/images/panel.png" width="410" alt="System panel">
  <img src="docs/images/calendar.png" width="410" alt="Calendar panel">
</p>

Screenshots are taken from the program running on Windows.

## What it does

- **Media**: what is playing, with cover, controls and the volume of that app
- **System**: processor, memory, graphics, network and disk, live in the capsule if you like
- **Notifications**: other apps' notifications in the hub instead of the Windows banners, with soft sounds you can change or turn off
- **Five looks**: classic, notch, notch in the colours of the album artwork, bubbles, artwork colours
- **In games**: clicks go through the hub to the game; hide it, keep it on screen, or let only notifications appear
- **Anywhere**: drag the capsule to any place on the screen; at the left and right edge it stands upright
- **Timers, stopwatch, focus sessions, calendar and reminders**
- **File shelf**: drop files, take them out elsewhere, copy or move them with progress
- **Clipboard history**: encrypted, off until you turn it on
- **Goes where you want it**: drag it with the mouse; at the left or right edge it stands upright
- **Sound, brightness, app launcher**, light and dark themes, English and Turkish

It is one native program (Rust and Direct2D), with **no account, no telemetry and no ads**.
[Measurements](docs/PERFORMANCE.md) · [Privacy](PRIVACY.md) · [Known limitations](docs/LIMITATIONS.md)

## Install

**[Get it from the Microsoft Store](https://apps.microsoft.com/detail/9mvfvfsnpvfw)**: signed by Microsoft, no SmartScreen warning, and it tells you about new versions.
In this version Windows also keeps showing its own notification banners, unless you turn on *Do not disturb* in Windows 11, or *Focus assist → Alarms only* in Windows 10.

Or use the installer from GitHub, which can show notifications only in the hub. Install one of the two, not both.

1. Download `DynamicHub-<version>-setup.exe` from [Releases](../../releases/latest).
2. Run it. No administrator rights are needed.

The GitHub installer is **not signed yet**, so Windows SmartScreen may warn: choose *More info → Run anyway*
if you trust it. You can compare its checksum with `SHA256SUMS.txt` in the release, or build it yourself.

| Shortcut | |
|---|---|
| `Ctrl+Alt+Space` | Open or close the hub |
| `Ctrl+Alt+V` | Clipboard history, if turned on |
| `Ctrl+Alt+H` | Hide or show |
| `Ctrl+Tab`, `Tab`, `Esc` | Tabs, controls, close |

## Build

Needs Windows, Rust (stable, MSVC) and NSIS 3 for the installer; see [Building and releasing](docs/RELEASE.md).

```powershell
cargo test --workspace
cargo build --release -p dynamic-hub
```

[Architecture](docs/ARCHITECTURE.md) · [Adding a widget](docs/WIDGETS.md). Issues and pull requests are welcome.

## License

[MIT](LICENSE). Components of others: [third-party notices](THIRD-PARTY-NOTICES.md).
