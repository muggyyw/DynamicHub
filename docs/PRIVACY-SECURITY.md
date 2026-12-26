# Security and privacy review

**No account, no telemetry. The program itself opens network connections only to Discord,
and only after the user set that up: to sign in and for profile pictures.** Downloads the user
starts are carried out by the Windows Background Intelligent Transfer Service. The copy from the
Microsoft Store asks the Store through Windows about once a day whether there is a new version
(`StoreContext`, can be switched off); Windows downloads, checks and installs it after the user
agrees. The copy from GitHub never looks for updates.

| Area | Measure |
|---|---|
| Privileges | Runs and installs as the current user. No service, driver, code injection, keyboard hook or administrator prompt |
| Foreground tracking | `SetWinEventHook`, out of context: Windows reports events, nothing is loaded into other programs |
| Clipboard | Off until enabled. Skips `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory=0`, `Clipboard Viewer Ignore` and excluded programs. Encrypted with DPAPI for the current user; count, age, entry size and picture size are bounded. **Passwords copied from programs that do not mark them are not recognised** |
| Notifications | Off until enabled; uses only `UserNotificationListener`, after the Windows consent prompt. Kept in memory only |
| Windows notification settings | While the hub shows notifications of other apps, the banner and sound switches of each app are off (can be disabled). The previous values are recorded first and restored on exit, on the next start after a crash, and on uninstall |
| Discord | Off until the user enters the id of an application of their own. Local pipe of the same Windows session only, opened without the right to act for the user. Sign-in with a proof key (PKCE) over HTTPS to `discord.com`; no secret is built in or asked for. The tokens are encrypted with DPAPI and deleted with *Remove*, *Disconnect* or *Delete stored data*. Names, messages and profile pictures (from `cdn.discordapp.com`, can be switched off) stay in memory. **Another program of the same user could pretend to be Discord and receive the token** |
| Audio | Only the output peak level is read (`IAudioMeterInformation`). Nothing is recorded |
| Files | The shelf stores paths. Clearing it never touches files. Transfers ask before replacing and remove only their own incomplete output |
| Downloads | `https://` only; names are sanitised; existing files are not overwritten; nothing is opened automatically |
| Links | Only `https://`, `http://` and `ms-settings:` can be added as shortcuts |
| Imported settings | Size-limited, parsed into fixed types and clamped. **Shortcuts in an imported file can start programs when clicked: import only files you trust** |
| Log | Technical events and error codes. Never clipboard, notification or media text, and no file names |
| Another program on the same account | Can read the same user's files and can ask Windows to decrypt DPAPI data. DPAPI protects against other users and a copied disk, not against malware running as the user |

Report problems at the support page shown under Settings → About.
