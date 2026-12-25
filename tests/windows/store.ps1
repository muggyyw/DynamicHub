<#
  Runs the Microsoft Store package on a test machine and takes the pictures for its Store page.
  With -Certify it also runs the Windows App Certification Kit. Not for a computer in daily use.
#>
param([Parameter(Mandatory)][string]$Stage, [Parameter(Mandatory)][string]$Out, [string]$Certify)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null; $Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing, System.Runtime.WindowsRuntime
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class S {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DM { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string n; public ushort sv, dv, size, extra; public uint fields; public int x, y; public uint o, fo; public short c, d, yr, tt, co; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string f; public ushort lp; public uint bpp, w, h, fl, hz, a, b, m, t, r1, r2, pw, ph; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int i, ref DM m);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DM m, int f);
  public static int Size(uint w, uint h) { var m = new DM(); m.size = (ushort)Marshal.SizeOf(typeof(DM)); EnumDisplaySettings(null, -1, ref m); m.w = w; m.h = h; m.fields = 0x180000; return ChangeDisplaySettings(ref m, 0); }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
}
'@
[void][S]::SetProcessDPIAware(); [void][S]::ShowWindow([S]::GetConsoleWindow(), 0)
$A = [System.Windows.Automation.AutomationElement]
$log = "$Out\store.md"; Set-Content $log '# Store package'
function Say($t) { Write-Host $t; Add-Content $log $t }
function Wait-For([scriptblock]$c, $ms = 8000) { $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt $ms) { $v = & $c; if ($v) { return $v }; Start-Sleep -Milliseconds 60 } }
function Hub { [S]::FindWindow('DynamicHub.Capsule', [NullString]::Value) }
function Win { [S]::FindWindow('DynamicHub.Settings', [NullString]::Value) }
function Press($h, $n) {
  $named = New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, $n)
  $e = Wait-For { $A::FromHandle($h).FindAll('Descendants', $named) | Where-Object { $_.Current.ControlType -ne [System.Windows.Automation.ControlType]::Text } | Select-Object -First 1 } 5000; if (-not $e) { throw "no control '$n'" }
  $o = $null
  if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$o)) { $o.Invoke() }
  elseif ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$o)) { $o.Toggle() }
  elseif ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$o)) { $o.Select() }
  else { throw "'$n' cannot be pressed" }
  Start-Sleep -Milliseconds 700
}
function Keys([byte[]]$k) { foreach ($x in $k) { [S]::keybd_event($x, 0, 0, 0) }; [array]::Reverse($k); foreach ($x in $k) { [S]::keybd_event($x, 0, 2, 0) }; Start-Sleep -Milliseconds 900 }
function Shot($name, $crop = $true) {
  # Message boxes the test machine opened on its own do not belong in the picture.
  foreach ($n in 1..10) { $d = [S]::FindWindow('#32770', [NullString]::Value); if ($d -eq [IntPtr]::Zero) { break }; [void][S]::PostMessage($d, 0x10, 0, 0); Start-Sleep -Milliseconds 300 }
  # The upper middle of the desktop: without the icons on the left and the task bar.
  [void][S]::SetCursorPos(8, 990); Start-Sleep -Milliseconds 500
  $x = 0; $w = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize.Width; $h = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize.Height; if ($crop) { $x = 160; $w = 1600; $h = 900 }
  $i = New-Object System.Drawing.Bitmap $w, $h; $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($x, 0, 0, 0, $i.Size); $g.Dispose(); $i.Save("$Out\$name.png"); $i.Dispose()
}
function Toast($title, $body, $id = 'Demo.Mail') {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  $x = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(5); $t = $x.GetElementsByTagName('text')
  [void]$t.Item(0).AppendChild($x.CreateTextNode($title)); [void]$t.Item(1).AppendChild($x.CreateTextNode($body))
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show([Windows.UI.Notifications.ToastNotification]::new($x))
}
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
$k = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'; New-Item $k -Force | Out-Null; Set-ItemProperty $k AllowDevelopmentWithoutDevLicense 1 -Type DWord
Add-AppxPackage -Register (Resolve-Path "$Stage\AppxManifest.xml").Path
$p = Get-AppxPackage muggy.DynamicHubHubIsle; if (-not $p) { throw 'not registered' }
Say "registered $($p.PackageFullName)"
$data = "$env:LOCALAPPDATA\Packages\$($p.PackageFamilyName)\LocalCache\Local\DynamicHub"
function Stop-Hub { Get-Process DynamicHub -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 700 }
function Start-Hub { Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!App"; if (-not (Wait-For { (Hub) -ne [IntPtr]::Zero } 10000)) { throw 'no window' }; Start-Sleep 2 }
function Log-Tail($t) { Say "$t log:"; Get-Content "$data\diagnostics.log" -Tail 14 -ErrorAction SilentlyContinue | ForEach-Object { Say "    $_" } }
$consent = 'SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener'
function Consents { foreach ($r in 'HKCU:', 'HKLM:') { Get-ChildItem "$r\$consent" -ErrorAction SilentlyContinue | ForEach-Object { "$r $($_.PSChildName)=$($_.GetValue('Value'))" } } }
try {
  function Permit($sub, $v) { foreach ($r in 'HKCU:', 'HKLM:') { $c = "$r\$consent$sub"; if (-not (Test-Path $c)) { New-Item $c -Force | Out-Null }; Set-ItemProperty $c Value $v } }
  # 1. As a new user: does Windows ask, and what does it answer? This machine may have access off as a whole.
  Say "consent before: $((Get-ItemProperty "HKCU:\$consent" -ErrorAction SilentlyContinue).Value) / $((Get-ItemProperty "HKLM:\$consent" -ErrorAction SilentlyContinue).Value)"
  Start-Hub; Press (Win) 'Next'; Press (Win) 'Next'; Press (Win) 'Notifications of other apps'; Start-Sleep 2; Shot 'store-refused' $false; Log-Tail 'refused'
  # 2. Access on as a whole, as on most computers, but this program not decided yet.
  Permit '' 'Allow'; Start-Sleep 6; Press (Win) 'Notifications of other apps'; Press (Win) 'Notifications of other apps'; Start-Sleep 5; Shot 'store-consent' $false
  Say "consent entries: $((Consents) -join ', ')"; Log-Tail 'asked'
  Stop-Hub; Start-Hub; Shot 'store-permission-missing' $false; Log-Tail 'started without an answer'
  # 3. Permission given in Windows while the hub runs, as the "Yes" of the prompt stores it.
  Permit "\$($p.PackageFamilyName)" 'Allow'; Start-Sleep 7; Log-Tail 'permission given later'; Stop-Hub
  New-Item 'HKCU:\Software\Classes\AppUserModelId\Demo.Mail' -Force | Out-Null; Set-ItemProperty 'HKCU:\Software\Classes\AppUserModelId\Demo.Mail' DisplayName 'Mail'
  Get-Process | Where-Object { $_.MainWindowTitle -eq 'System Properties' } | ForEach-Object { [void]$_.CloseMainWindow() }
  Say "screen: change $([S]::Size(1920, 1080))"
  Start-Sleep 3
  $text = @{
    en = @{ System = 'System'; Timers = 'Timers'; Calendar = 'Calendar'; Ten = '10 min'; Settings = 'Settings'; Look = 'Appearance'; Title = 'Lunch at 12:30?'; Body = 'The new place around the corner' }
    tr = @{ System = 'Sistem'; Timers = 'Zamanlayıcılar'; Calendar = 'Takvim'; Ten = '10 dk'; Settings = 'Ayarlar'; Look = 'Görünüm'; Activities = 'Etkinlikler'; Title = 'Öğle yemeği 12:30?'; Body = 'Köşedeki yeni yer' }
  }
  foreach ($l in 'en', 'tr') {
    $t = $text[$l]
    try {
      Stop-Hub; Remove-Item "$data\timers.json*" -ErrorAction SilentlyContinue; $f = "$data\settings.json"; $s = Get-Content $f -Raw | ConvertFrom-Json
      $s.onboarded = $true; $s.language = $l; $s.scale = 1.7; $s.last_tab = 'system'; ($s.widgets | Where-Object { $_.id -eq 'notifications' }).enabled = $true
      [IO.File]::WriteAllText($f, ($s | ConvertTo-Json -Depth 8)); Start-Hub
      Keys 0x11, 0x12, 0x20; Press (Hub) $t.System; Start-Sleep 9; Shot "store-$l-1-system"
      Press (Hub) $t.Calendar; Shot "store-$l-3-calendar"
      Press (Hub) $t.Timers; Press (Hub) $t.Ten; Start-Sleep 2; Shot "store-$l-4-timers"
      Press (Hub) $t.System; Keys 0x1B; Keys 0x1B; Start-Sleep 1; Shot "store-$l-6-capsule"
      Toast $t.Title $t.Body; Start-Sleep 2; Shot "store-$l-2-notification"; Start-Sleep 6
      Log-Tail $l
      Keys 0x11, 0x12, 0x20; Press (Hub) $t.Settings; [void](Wait-For { (Win) -ne [IntPtr]::Zero }); [void][S]::SetWindowPos((Win), 0, 530, 110, 0, 0, 5); Press (Win) $t.Look; Shot "store-$l-5-settings"
    } catch { Say "$l failed: $_"; Shot "store-$l-failed" $false }
  }
  # 4. Banner and sound of the sender switched off by the user in Windows: the hub still shows it and plays its sound.
  $n = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Demo.Mail'; if (-not (Test-Path $n)) { New-Item $n -Force | Out-Null }
  Set-ItemProperty $n ShowBanner 0 -Type DWord; Set-ItemProperty $n SoundFile ''
  Press (Win) $text.tr.Activities; Press (Win) 'Aç'; Start-Sleep 4; Shot 'store-banners' $false; Say "opened: $((Get-Process SystemSettings -ErrorAction SilentlyContinue).Count) settings page of Windows"; Get-Process SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force; [void][S]::PostMessage((Win), 0x10, 0, 0); Start-Sleep 1
  function Heard { @(Get-Content "$data\diagnostics.log" | Select-String '\[sound\]').Count }
  $before = Heard; Toast 'Yalnızca hub' 'Windows bildirimi kapalı'; Start-Sleep 2; Shot 'store-only-hub' $false; Start-Sleep 1
  Say "sound attempts of the hub: $before before, $(Heard) after one notification"; Log-Tail 'only hub'
  # 5. Switched on in the list of widgets: Windows is asked.
  Stop-Hub; $s = Get-Content $f -Raw | ConvertFrom-Json; ($s.widgets | Where-Object { $_.id -eq 'notifications' }).enabled = $false; [IO.File]::WriteAllText($f, ($s | ConvertTo-Json -Depth 8)); Start-Hub
  Keys 0x11, 0x12, 0x20; Press (Hub) 'Ayarlar'; [void](Wait-For { (Win) -ne [IntPtr]::Zero }); Press (Win) 'Etkinlikler'; Press (Win) 'Bildirimler'; Start-Sleep 5; Shot 'store-permission-asked' $false; Log-Tail 'switched on in the list'
  # 6. The question about a new version. This copy has no licence from the Store, so the Store cannot install
  # anything: pressing Update has to end in the Store app, not in a crash.
  Stop-Hub; $s = Get-Content $f -Raw | ConvertFrom-Json; $s.language = 'tr'; [IO.File]::WriteAllText($f, ($s | ConvertTo-Json -Depth 8))
  Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!App" '--test-update'; [void](Wait-For { (Hub) -ne [IntPtr]::Zero } 10000)
  Start-Sleep 9; Shot 'store-update-question' $false; Press (Hub) 'Güncelle'; Start-Sleep 4; Shot 'store-update-pressed' $false
  Say "still running after Update: $([bool](Get-Process DynamicHub -ErrorAction SilentlyContinue))"; Log-Tail 'update'
} catch { Say "FAILED: $_"; Shot 'store-failed' $false } finally { Stop-Hub; Remove-AppxPackage $p }
if ($Certify) {
  $w = [Diagnostics.Stopwatch]::StartNew(); $kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
  if (-not (Test-Path $kit)) { Say 'App Certification Kit not installed' } else {
    & $kit reset | Out-Null; & $kit test -appxpackagepath (Resolve-Path $Certify).Path -reportoutputpath "$Out\wack.xml" 2>&1 | Select-Object -Last 5 | ForEach-Object { Say "    $_" }
    if (Test-Path "$Out\wack.xml") { $x = [xml](Get-Content "$Out\wack.xml"); Say "certification kit: $($x.REPORT.OVERALL_RESULT) after $([int]$w.Elapsed.TotalSeconds) s"; $x.SelectNodes('//TEST') | ForEach-Object { $r = $_.RESULT.InnerText.Trim(); if ($r -ne 'PASS') { Say "- $r $($_.NAME) (optional: $($_.OPTIONAL)): $(($_.MESSAGES.MESSAGE.TEXT) -join ' / ')" } } }
  }
}
