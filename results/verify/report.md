# Verification report

- Microsoft Windows Server 2025 Datacenter build 26100, AMD EPYC 9V74 80-Core Processor                , 4 logical processors, 16 GB RAM (virtual machine)
- Display 1024x768; 2026-12-27T23:27:57

| Result | Check | Detail |
|---|---|---|
| PASS | Silent per-user installation | program 1.84 MB, setup 0.7 MB |
| PASS | Version information and signature state | Dynamic Hub 1.7.0; signature: NotSigned |
| PASS | First start shows the introduction |  |
| PASS | Introduction can be completed through UI Automation |  |
| PASS | Capsule is centred at the top | 150x30 at 437,8 |
| PASS | Clicks beside the capsule reach the window below |  |
| measured | Idle, clock visible (30 s) | 0.000 % of one core, 0.000 % of all 4; working set 39.5 MB, private working set 7.1 MB, private bytes 13.3 MB; 16 threads, 356 handles, 30 GDI |
| PASS | Start-up time | process start to visible capsule, warm, 5 runs: 70, 67, 67, 84, 67 ms (30 ms polling) |
| PASS | Second start talks to the first |  |
| PASS | Panel: Quick controls |  |
| PASS | Panel: Media |  |
| PASS | Panel: Sound |  |
| PASS | Panel: Timers |  |
| PASS | Panel: File shelf |  |
| PASS | Panel: Transfers |  |
| PASS | Panel: Calendar |  |
| PASS | Panel: Apps |  |
| PASS | Panel: System |  |
| PASS | System values agree with Windows | shown: 2.7 GB / 16.0 GB; Windows: 2.7 of 16 GB |
| measured | System panel open, sampling (10 s) | 0.312 % of one core, 0.078 % of all 4; working set 66.2 MB, private working set 20.3 MB, private bytes 28.2 MB; 22 threads, 589 handles, 61 GDI |
| PASS | Escape closes, focus returns |  |
| PASS | Mouse click opens the panel |  |
| PASS | Click elsewhere closes the panel |  |
| PASS | Launcher finds and starts Notepad |  |
| PASS | Media controls follow a real session |  |
| PASS | The volume of the program that plays can be set | 0.6 -> 0.235714286565781 |
| PASS | Timer: start, compact and expanded capsule |  |
| PASS | Timer finishes with a notification |  |
| PASS | Timer survives a restart |  |
| measured | Running timer on screen (10 s) | 0.156 % of one core, 0.039 % of all 4; working set 33.8 MB, private working set 5.5 MB, private bytes 8.1 MB; 17 threads, 315 handles, 22 GDI |
| PASS | Timer can be removed |  |
| PASS | Files dragged from another window land on the shelf |  |
| PASS | Clearing the shelf keeps the originals |  |
| PASS | Download through the Windows transfer service | LICENSE, 3208 bytes |
| PASS | Clipboard history: opt-in, encrypted, private formats skipped | files: clipboard.dat, diagnostics.log, settings.json, settings.json.bak, timers.json, timers.json.bak |
| PASS | Notification access answers honestly | state shown: Access is turned off; Allow notification access for the hub in Windows settings. |
| PASS | Prepare this machine for notifications | 0 0 |
| PASS | Notifications of other apps: in the hub, without the banner of Windows | banner without hub: True; shown in hub: True; banner with hub: False; held: test banner=0 sound='', loud banner=0 sound='', silent banner=0 sound=none |
| PASS | Windows gets its notification settings back | after closing: test banner= sound=none, loud banner=1 sound='C:\own.wav', silent banner=0 sound=none; banner again: True; after a crash: banner=0 sound='', repaired: banner=1 sound='C:\own.wav' |
| PASS | Capsule keeps the last tab | Processor 7%, Memory 17% |
| measured | System summary in the capsule (30 s) | 0.833 % of one core, 0.208 % of all 4; working set 44.6 MB, private working set 12.3 MB, private bytes 16.6 MB; 20 threads, 454 handles, 22 GDI |
| PASS | Sound settings |  |
| PASS | Every settings page opens |  |
| PASS | Start with Windows can be switched on and off | "C:\Users\runneradmin\AppData\Local\Programs\DynamicHub\DynamicHub.exe" --startup |
| PASS | Alignment changes at once |  |
| PASS | Screen edge changes at once |  |
| PASS | Tab key moves a visible focus | focused: Anywhere (ControlType.TabItem) |
| PASS | The mouse wheel scrolls every settings page | General/page scrolls, General/tabs scrolls, Appearance/page scrolls, Appearance/tabs scrolls, Position/page scrolls, Position/tabs scrolls, Activities/page scrolls, Activities/tabs scrolls, Interaction/page scrolls, Interaction/tabs scrolls, Privacy/page scrolls, Privacy/tabs scrolls, Advanced/page fits, Advanced/tabs fits, About/page fits, About/tabs fits |
| PASS | Settings window closes without ending the program |  |
| PASS | Light theme |  |
| PASS | Turkish |  |
| PASS | Scale 150 % |  |
| PASS | Reduced motion |  |
| PASS | High contrast |  |
| PASS | Hides for a fullscreen window and returns |  |
| PASS | A notification appears over a fullscreen window for a moment | shown, no focus taken, hidden again; not shown when switched off |
| PASS | In a fullscreen game the capsule stays and clicks go to the game |  |
| PASS | A game in a window that holds the pointer gets the clicks |  |
| PASS | A game Windows knows gets the clicks, another window does not |  |
| PASS | Clicks go through always, or never, when set so |  |
| PASS | Settings of the version with Discord keep the widgets |  |
| PASS | Damaged settings are recovered | settings.json settings.json.bak settings.json.corrupt |
| PASS | Ended by force, starts again |  |
| PASS | Interrupted animations: 60 fast open/close | height 30 |
| PASS | No growth after 150 panel cycles | private 11.5 -> 12.2 MB, handles 376 -> 382, GDI 25 -> 25 |
| measured | Idle again after use (30 s) | 1.302 % of one core, 0.325 % of all 4; working set 36.3 MB, private working set 6.1 MB, private bytes 8.8 MB; 15 threads, 325 handles, 22 GDI |
| PASS | Frame times while animating | 26 frames in 401 ms = 62 fps, display 64 Hz, draw avg 1.93 ms, max 3.51 ms; 31 frames in 477 ms = 63 fps, display 64 Hz, draw avg 0.95 ms, max 3.69 ms; 26 frames in 399 ms = 63 fps, display 64 Hz, draw avg 2.10 ms, max 2.79 ms; 31 frames in 478 ms = 63 fps, display 64 Hz, draw avg 0.95 ms, max 3.65 ms; 26 frames in 399 ms = 63 fps, display 64 Hz, draw avg 1.85 ms, max 2.67 ms; 31 frames in 477 ms = 63 fps, display 64 Hz, draw avg 0.86 ms, max 3.53 ms |
| PASS | A new version is offered; later means later |  |
| PASS | An installation from GitHub does not ask the Store |  |
| PASS | Pictures in the middle of an animation (half speed) |  |
| PASS | Capsule dragged to the left edge stands upright | 46x80 at 8,267 |
| PASS | Panel opens inwards from the left edge | 46x80 at 8,267 |
| PASS | Capsule dragged to the right edge stands upright | 46x80 at 970,267 |
| PASS | Panel opens inwards from the right edge | 46x80 at 970,267 |
| PASS | Upright capsule survives a restart | 46x80 at 970,267 |
| PASS | Upright capsule with a running timer | 46x66 at 970,274 |
| PASS | Position page |  |
| PASS | Dragged back to the top it lies down where it is dropped | 150x30, middle 307; near the middle it snaps to 512 |
| PASS | Dropped anywhere it stays there and opens towards the middle | upper 283,254; lower 539,599 |
| measured | Idle after dragging (10 s) | 0.469 % of one core, 0.117 % of all 4; working set 36.5 MB, private working set 6.1 MB, private bytes 8.8 MB; 17 threads, 335 handles, 22 GDI |
| PASS | Installer and uninstaller in Turkish | all 4 texts correct |
| PASS | Upgrade over a running copy keeps settings |  |
| PASS | Uninstall while running removes the program, keeps data |  |
| PASS | Optional data removal |  |
| not verified | Several monitors, mixed DPI, changing monitors | the test machine has one virtual display; placement logic has unit tests |
| not verified | Battery and brightness changes | the test machine has neither |
| not verified | Bluetooth and device switching | no such hardware |
| not verified | Sleep and resume | not possible on the test machine |

0 failed.
