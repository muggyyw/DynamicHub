# Known limitations

| Area | What to expect |
|---|---|
| Signing | The installer from GitHub is not signed; SmartScreen warns on first start. The Microsoft Store version is signed by Microsoft |
| Notifications of other apps | Windows decides through a consent prompt meant for programs with package identity, so some systems may refuse. Without change events (normal installer) the hub looks once a second |
| Do not disturb | The hub's own mode is separate from that of Windows |
| Notifications only in the hub | The hub turns off "Show notification banners" and "Play a sound" per app, as the Windows settings page does, and restores the previous values when it hides or closes. The first notification ever of an app Windows has not listed yet may still show a banner. If the hub is ended by force, they stay off until it starts again. Not available in the Microsoft Store version, which may not change these settings: there, Windows shows its banners too, unless Do not disturb is on |
| Output device switching | Windows has no public interface; the hub opens the Windows sound settings instead |
| Brightness | Only displays that report it to Windows, normally laptop panels |
| Media | Only apps that report to Windows (`GlobalSystemMediaTransportControls`). Controls an app does not support are disabled |
| Level animation | Follows the overall output level, not one app and not a frequency spectrum |
| Clipboard | Passwords are recognised only when the source program marks them. The source program is not always known |
| Temperatures, fan speeds | Not shown: Windows has no reliable general interface |
| Disk activity, GPU | From Windows performance counters; hidden when a counter is missing |
| Transfers | Only copies and moves started from the shelf. Explorer's own transfers are not visible |
| Downloads | Only those started in the hub. Browser downloads are not visible |
| Calendar | Local reminders only; no account is connected |
| Fullscreen | The hub hides, and by default appears only for notifications. A game that takes the display for itself (exclusive fullscreen) may still cover it; the sound plays all the same. Nothing appears during presentations. A fullscreen window on another display does not hide it |
| Clicks through the hub in games | A game is recognised when it covers the screen, keeps the pointer inside its window, or is on the Game Bar's list. For any other game choose *Always* under *Settings → Position*. While clicks go through, the hub opens with the keyboard shortcut or the notification area icon, and files cannot be dropped on it |
| Volume of the player | Sets the program's volume in Windows. The slider inside the program, such as Spotify's, is separate and does not move; both apply together |
| Elevated programs in front | Windows does not deliver some input from the hub to them; opening the hub still works |
| Architecture | Built and tested for x64 only |
| Plug-ins | The interface is designed (see WIDGETS.md), not implemented |

## Not verified on real hardware

The test machine is a virtual Windows Server 2025 with one display and no sound device. These
are implemented but have not been seen working there: volume, microphone and per-app sound,
the level animation, Bluetooth and device changes, battery, brightness, several monitors and
mixed scaling, sleep and resume. A fullscreen window stood in for a game. Media controls were verified with a test session, not with
Spotify or a browser. Windows 10 and Windows 11 desktop editions were not tested.
