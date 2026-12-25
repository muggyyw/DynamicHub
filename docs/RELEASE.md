# Building and releasing

Requires Windows, Rust (stable, MSVC) and NSIS 3.

```powershell
cargo test --workspace
cargo build --release -p dynamic-hub --target x86_64-pc-windows-msvc
New-Item -ItemType Directory -Force dist
makensis /DVERSION=1.3.0 "/DEXE=..\target\x86_64-pc-windows-msvc\release\DynamicHub.exe" installer\hub.nsi
packaging\msix\build.ps1 -Exe target\x86_64-pc-windows-msvc\release\DynamicHub.exe   # optional
```

The last command makes the package for the Microsoft Store. `tests/windows/store.ps1` runs it
on a test machine, takes the pictures for the Store page and runs the certification kit. Raise
the version before each upload.

The installer is self-contained and works offline. `/S` installs silently;
`Uninstall.exe /S` keeps user data, `/S /PURGE` removes it.

`.github/workflows/windows.yml` does the same on GitHub and runs `tests/windows/verify.ps1`.
The report, screenshots and installer are attached to the run. A tag such as `v1.2.0`
(equal to the version in `Cargo.toml`) also publishes the installer as a release.

## Open points

1. **Sign.** The binaries are *not signed* yet, so SmartScreen warns. With a code-signing
   certificate: `signtool sign /fd SHA256 /a /tr <timestamp server> /td SHA256 <file>` for
   the executable *before* building the installer, then for the installer and the MSIX.
   The MSIX `Publisher` must equal the certificate subject. Keep keys outside the repository.
2. **Updates.** The Store copy offers new versions itself (`update.rs`); `--test-update` shows the
   question without one. The GitHub copy checks nothing, and its About page says so. Adding it needs an
   HTTPS endpoint with a version manifest signed by an offline key (for example Ed25519)
   whose public half is compiled in, plus a check of the installer's own signature before
   it runs. Do not ship an updater without both.
3. **Version.** Change it once, in `Cargo.toml`.
4. **Privacy.** Update `PRIVACY-SECURITY.md` if any of this changes.
