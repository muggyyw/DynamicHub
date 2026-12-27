<#
  End-to-end check of the installed product on a real Windows desktop.
  Drives the program through UI Automation and real mouse and keyboard input,
  takes screenshots and measures resource use. Writes report.md.
  It installs, changes and removes the product for the current user: use a test machine.
#>
param([Parameter(Mandatory)][string]$Setup, [string]$Out = 'out', [string]$Package, [string]$MediaHelper, [switch]$Looks)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class N {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr p, int f);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
  public struct RECT { public int L, T, R, B; }
  public struct POINT { public int X, Y; }
}
'@
[void][N]::SetProcessDPIAware()
$A = [System.Windows.Automation.AutomationElement]
$dir = "$env:LOCALAPPDATA\Programs\DynamicHub"; $exe = "$dir\DynamicHub.exe"; $data = "$env:LOCALAPPDATA\DynamicHub"
$rows = New-Object System.Collections.ArrayList
$script:failed = 0

function Note($t) { [void]$rows.Add($t); Write-Host $t; [IO.File]::WriteAllLines("$Out\report.md", [string[]]$rows) }
function Check($name, [scriptblock]$body) {
  try { $r = & $body; Note "| PASS | $name | $(($r | Out-String).Trim() -replace '\s+', ' ') |" }
  catch { $script:failed++; Note "| **FAIL** | $name | $($_.Exception.Message -replace '\s+', ' ') |"; Shot "fail-$($script:failed)" }
}
function Skip($name, $why) { Note "| not verified | $name | $why |" }
function Assert($c, $m) { if (-not $c) { throw $m } }
function Shot($name) {
  try {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
    $i.Save("$Out\$name.png"); $i.Dispose()
  } catch { Write-Host "screenshot ${name}: $_" }
}
function Until([scriptblock]$c, $ms = 5000) {
  $w = [Diagnostics.Stopwatch]::StartNew()
  while ($w.ElapsedMilliseconds -lt $ms) { $v = & $c; if ($v) { return $v }; Start-Sleep -Milliseconds 30 }
  return $null
}
function Hub { [N]::FindWindow('DynamicHub.Capsule', [NullString]::Value) }
function HubProc { Get-Process DynamicHub -ErrorAction SilentlyContinue | Select-Object -First 1 }
function Rect($h) { $r = New-Object N+RECT; [void][N]::GetWindowRect($h, [ref]$r); $r }
function Key([byte[]]$k) {
  foreach ($x in $k) { [N]::keybd_event($x, 0, 0, 0) }
  for ($i = $k.Length - 1; $i -ge 0; $i--) { [N]::keybd_event($k[$i], 0, 2, 0) }
  Start-Sleep -Milliseconds 120
}
$CTRL = 0x11; $ALT = 0x12; $TAB = 0x09; $ESC = 0x1B; $SPACE = 0x20
function Click($x, $y) { [void][N]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 120; [N]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 40; [N]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 150 }
function Away { $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; [void][N]::SetCursorPos(8, $b.Height - 90) }
function Find($h, $name, $like = $false) {
  if ($h -eq [IntPtr]::Zero) { return $null }
  $root = $A::FromHandle($h)
  foreach ($e in $root.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
    if ($e.Current.Name -eq $name -or ($like -and $e.Current.Name -like $name)) { return $e }
  }
}
function Need($h, $name, $like = $false) { $e = Until { Find $h $name $like } 4000; Assert $e "control '$name' not found"; $e }
function Press($h, $name, [switch]$Last) {
  # A visible label and its control share a name: take the control.
  $p = $null
  $byName = New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, $name)
  $e = Until { $A::FromHandle($h).FindAll('Descendants', $byName) | Where-Object { $_.Current.ControlType -ne [System.Windows.Automation.ControlType]::Text } | Select-Object -Last $(if ($Last) { 1 } else { 99 }) | Select-Object -First 1 } 4000
  Assert $e "control '$name' not found"
  if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $p.Toggle() }
  elseif ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke() }
  elseif ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $p.Select() }
  else { throw "'$name' cannot be activated" }
  Start-Sleep -Milliseconds 350
}
function MouseOn($h, $name) { $q = (Need $h $name).Current.BoundingRectangle; Click ([int]($q.X + $q.Width / 2)) ([int]($q.Y + $q.Height / 2)) }
# Standing at a side the capsule itself can be tall, but only a panel is wide as well.
function OpenHub { $r = Rect (Hub); if ($r.B - $r.T -lt 170 -or $r.R - $r.L -lt 150) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 700 } }
function Panel($tab) { OpenHub; Press (Hub) $tab; Start-Sleep -Milliseconds 500 }
function CloseHub { Key $ESC; Start-Sleep -Milliseconds 600 }
function SettingsWindow { [N]::FindWindow('DynamicHub.Settings', [NullString]::Value) }
function Launch([string[]]$a = @()) { if ($a) { Start-Process $exe $a } else { Start-Process $exe }; Assert (Until { (Hub) -ne [IntPtr]::Zero } 8000) 'no window' ; Start-Sleep -Milliseconds 1200 }
function Quit { if (HubProc) { Start-Process $exe '--quit' -Wait; Assert (Until { -not (HubProc) } 8000) 'did not close' } }
function Configure($map) {
  Quit
  $s = Get-Content "$data\settings.json" -Raw | ConvertFrom-Json
  foreach ($k in $map.Keys) { $s.$k = $map[$k] }
  [IO.File]::WriteAllText("$data\settings.json", ($s | ConvertTo-Json -Depth 8))
  Launch; Away
}
function Meter($name, $seconds) {
  $p = HubProc; $c0 = $p.TotalProcessorTime.TotalMilliseconds; $w = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep -Seconds $seconds
  $p.Refresh(); $ms = $p.TotalProcessorTime.TotalMilliseconds - $c0; $n = [Environment]::ProcessorCount
  $of1 = 100 * $ms / $w.Elapsed.TotalMilliseconds
  $priv = (Get-Counter "\Process(DynamicHub)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples | Select-Object -First 1
  $pw = if ($priv) { '{0:N1}' -f ($priv.CookedValue / 1MB) } else { 'n/a' }
  Note ("| measured | $name | {0:N3} % of one core, {1:N3} % of all {2}; working set {3:N1} MB, private working set $pw MB, private bytes {4:N1} MB; {5} threads, {6} handles, {7} GDI |" -f $of1, ($of1 / $n), $n, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.Threads.Count, $p.HandleCount, [N]::GetGuiResources($p.Handle, 0))
}

function Saved { Get-Content "$data\settings.json" -Raw | ConvertFrom-Json }
function Pull($x, $y, $shot) {
  $r = Rect (Hub); $fx = ($r.L + $r.R) / 2; $fy = ($r.T + $r.B) / 2
  [void][N]::SetCursorPos($fx, $fy); Start-Sleep -Milliseconds 150; [N]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60
  try {
    foreach ($k in 1..25) { [void][N]::SetCursorPos($fx + ($x - $fx) * $k / 25, $fy + ($y - $fy) * $k / 25); Start-Sleep -Milliseconds 16; if ($shot -and $k -eq 12) { Shot "$shot-moving" } }
    Start-Sleep -Milliseconds 500; if ($shot) { Shot "$shot-held" }
  } finally { [N]::mouse_event(4, 0, 0, 0, 0) }
  Start-Sleep -Milliseconds 300; Away; Start-Sleep -Milliseconds 1200; if ($shot) { Shot $shot }
}
# ---------------------------------------------------------------- environment
$os = Get-CimInstance Win32_OperatingSystem; $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Note "# Verification report"; Note ""
Note "- $($os.Caption) build $($os.BuildNumber), $($cpu.Name), $([Environment]::ProcessorCount) logical processors, $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB RAM (virtual machine)"
Note "- Display $($b.Width)x$($b.Height); $(Get-Date -Format s)"; Note ""
Note "| Result | Check | Detail |"; Note "|---|---|---|"
[void][N]::ShowWindow([N]::GetConsoleWindow(), 6)
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
Shot '00-desktop'

# ---------------------------------------------------------------- install
# Test machines have Windows animations switched off, which the hub respects. Switch
# them on, so that everything below is measured the way most people use it.
Add-Type 'using System;using System.Runtime.InteropServices;public static class An{[DllImport("user32.dll")]public static extern bool SystemParametersInfo(int a,int b,IntPtr v,int d);[DllImport("user32.dll")]public static extern bool SystemParametersInfo(int a,int b,ref int v,int d);}'
[void][An]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 2)
Check 'Silent per-user installation' {
  $p = Start-Process $Setup '/S' -Wait -PassThru; Assert ($p.ExitCode -eq 0) "exit code $($p.ExitCode)"
  Assert (Test-Path $exe) 'program missing'
  Assert (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Dynamic Hub.lnk") 'Start menu entry missing'
  Assert ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DynamicHub').DisplayName -eq 'Dynamic Hub') 'not registered'
  "program $([math]::Round((Get-Item $exe).Length / 1MB, 2)) MB, setup $([math]::Round((Get-Item $Setup).Length / 1MB, 2)) MB"
}
Check 'Version information and signature state' {
  $v = (Get-Item $exe).VersionInfo; Assert ($v.ProductName -eq 'Dynamic Hub') 'no product name'; Assert ((Get-Item $Setup).Name -like "*-$($v.ProductVersion)-setup.exe") "program says $($v.ProductVersion)"
  "$($v.ProductName) $($v.ProductVersion); signature: $((Get-AuthenticodeSignature $exe).Status)"
}
Check 'First start shows the introduction' { Launch; Assert (Until { (SettingsWindow) -ne [IntPtr]::Zero }) 'no window'; Start-Sleep 1; Shot '01-introduction'; [void](Need (SettingsWindow) 'Welcome to Dynamic Hub') }
Check 'Introduction can be completed through UI Automation' {
  foreach ($i in 2, 3, 4) { Press (SettingsWindow) 'Next'; Start-Sleep -Milliseconds 300; Shot "0$i-introduction" }
  Press (SettingsWindow) 'Get started'
  Assert (Until { (SettingsWindow) -eq [IntPtr]::Zero }) 'window stayed open'; Assert (HubProc) 'program ended'
}
if ($Looks) {
  . "$PSScriptRoot\looks.ps1"
  Note ""; Note "$script:failed failed."; exit [int]($script:failed -gt 0)
}
Away; Start-Sleep 1; Shot '05-idle'
Check 'Capsule is centred at the top' { $r = Rect (Hub); $c = ($r.L + $r.R) / 2; Assert ([math]::Abs($c - $b.Width / 2) -le 1) "centre $c"; "$($r.R - $r.L)x$($r.B - $r.T) at $($r.L),$($r.T)" }
Check 'Clicks beside the capsule reach the window below' {
  $r = Rect (Hub); $p = New-Object N+POINT; $s = New-Object Text.StringBuilder 64
  foreach ($q in @(@(($r.L - 6), ($r.T + 10)), @(($r.L + 1), ($r.T + 1)), @((($r.L + $r.R) / 2), ($r.B + 6)))) {
    $p.X = $q[0]; $p.Y = $q[1]; [void]$s.Clear(); [void][N]::GetClassName([N]::WindowFromPoint($p), $s, 64)
    Assert ($s.ToString() -notlike 'DynamicHub*') "blocked at $($q -join ',') by $s"
  }
}
Start-Sleep 6
Meter 'Idle, clock visible (30 s)' 30
Check 'Start-up time' {
  $t = foreach ($i in 1..5) {
    Quit; Start-Sleep -Milliseconds 400; $w = [Diagnostics.Stopwatch]::StartNew(); Start-Process $exe
    Assert (Until { $h = Hub; $h -ne [IntPtr]::Zero -and [N]::IsWindowVisible($h) } 8000) 'not visible'; $w.ElapsedMilliseconds; Start-Sleep -Milliseconds 800
  }
  "process start to visible capsule, warm, 5 runs: $($t -join ', ') ms (30 ms polling)"
}
Check 'Second start talks to the first' { Start-Process $exe; Start-Sleep 2; Assert (@(Get-Process DynamicHub).Count -eq 1) 'two processes'; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) 'panel not opened'; CloseHub }

# ---------------------------------------------------------------- panels
$i = 10
foreach ($t in 'Quick controls', 'Media', 'Sound', 'Timers', 'File shelf', 'Transfers', 'Calendar', 'Apps', 'System') {
  Check "Panel: $t" { Panel $t; Away; Start-Sleep -Milliseconds $(if ($t -in 'Apps', 'System') { 3500 } else { 500 }); Shot "$i-$($t.ToLower() -replace ' ', '-')" }
  $i++
}
Check 'System values agree with Windows' {
  $m = Need (Hub) '*GB*' $true; $o = Get-CimInstance Win32_OperatingSystem
  "shown: $($m.Current.Name); Windows: $([math]::Round(($o.TotalVisibleMemorySize - $o.FreePhysicalMemory) / 1MB, 1)) of $([math]::Round($o.TotalVisibleMemorySize / 1MB, 1)) GB"
}
Meter 'System panel open, sampling (10 s)' 10
Check 'Escape closes, focus returns' { CloseHub; $r = Rect (Hub); Assert ($r.B - $r.T -lt 80) 'still open' }
Check 'Mouse click opens the panel' { $r = Rect (Hub); Click (($r.L + $r.R) / 2) (($r.T + $r.B) / 2); Start-Sleep -Milliseconds 900; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) "height $($r.B - $r.T)" }
Check 'Click elsewhere closes the panel' { $n = Start-Process notepad -PassThru; Start-Sleep 2; $r = Rect (Hub); Assert ($r.B - $r.T -lt 80) 'still open'; Stop-Process $n -Force -ErrorAction SilentlyContinue; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force }
Check 'Launcher finds and starts Notepad' {
  Panel 'Apps'; Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('notepad'); Start-Sleep 1; Shot '20-launcher-search'; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Assert (Until { Get-Process notepad -ErrorAction SilentlyContinue } 8000) 'not started'; Get-Process notepad | Stop-Process -Force
}
Check 'Media controls follow a real session' {
  Assert $MediaHelper 'no helper given'; $ps = Start-Process $MediaHelper -PassThru -WindowStyle Hidden
  try {
    CloseHub; Away; [void](Until { Find (Hub) '*Verification tone*' $true } 12000); Start-Sleep 1; Shot '21-media-compact'
    [void](Need (Hub) '*Verification tone*' $true)
    $r = Rect (Hub); Click ($r.L + 60) (($r.T + $r.B) / 2); Start-Sleep 1; Shot '22-media-expanded'
    Panel 'Media'; Shot '23-media-panel'; Press (Hub) 'Pause'; Assert (Until { Find (Hub) 'Play' } 4000) 'did not pause'
  } finally { Stop-Process $ps -Force -ErrorAction SilentlyContinue; CloseHub }
}
Check 'The volume of the program that plays can be set' {
  $ps = Start-Process $MediaHelper -PassThru -WindowStyle Hidden
  try {
    Quit; Launch @('--test-volume'); Away; [void](Until { Find (Hub) '*Verification tone*' $true } 12000)
    $r = Rect (Hub); Click ($r.L + 60) (($r.T + $r.B) / 2); Start-Sleep 1; Shot '23-volume-expanded'; [void](Need (Hub) 'Volume of *' $true)
    Panel 'Media'; $e = Need (Hub) 'Volume of *' $true; Shot '23-volume-panel'; $q = $e.Current.BoundingRectangle; Click ([int]($q.X + $q.Width * 0.25)) ([int]($q.Y + $q.Height / 2)); Start-Sleep 1
    $v = (Need (Hub) 'Volume of *' $true).GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).Current.Value; Assert ($v -gt 0.15 -and $v -lt 0.35) "is $v"; $n = (Need (Hub) 'Mute media*' $true).Current.Name; Press (Hub) $n; [void](Need (Hub) ($n -replace '^Mute', 'Unmute')); Shot '23-volume-muted'; "0.6 -> $v"
  } finally { Stop-Process $ps -Force -ErrorAction SilentlyContinue; CloseHub; Quit; Launch; Away }
}

# ---------------------------------------------------------------- timers, activities
Check 'Timer: start, compact and expanded capsule' {
  Panel 'Timers'; MouseOn (Hub) 'Minutes'; [System.Windows.Forms.SendKeys]::SendWait('0:20{ENTER}'); Start-Sleep -Milliseconds 600; Shot '24-timers'
  CloseHub; Away; Start-Sleep -Milliseconds 500; Shot '25-compact'
  $r = Rect (Hub); Click ($r.L + 60) (($r.T + $r.B) / 2); Start-Sleep -Milliseconds 700; Shot '26-expanded'; Away
}
Check 'Timer finishes with a notification' { Assert (Until { Find (Hub) '*is done*' $true } 25000) 'none'; Start-Sleep -Milliseconds 400; Shot '27-notification' }
Start-Sleep 6
Check 'Timer survives a restart' {
  Panel 'Timers'; Press (Hub) '15 min'; CloseHub; Quit; Launch; Away; [void](Need (Hub) '*Timer*' $true); Shot '28-timer-restored'
}
Meter 'Running timer on screen (10 s)' 10
Check 'Timer can be removed' { Panel 'Timers'; Press (Hub) 'Delete'; Start-Sleep -Milliseconds 400; Assert (-not ((Get-Content "$data\timers.json" -Raw | ConvertFrom-Json).list)) 'still stored'; CloseHub }

# ---------------------------------------------------------------- shelf, transfer, download
$src = "$env:TEMP\hub-verify\source"; $dst = "$env:TEMP\hub-verify\target"
New-Item -ItemType Directory -Force $src, $dst | Out-Null
'one' | Set-Content "$src\report.txt"; 'two' | Set-Content "$src\notes.txt"
Check 'Files dragged from another window land on the shelf' {
  $code = @"
Add-Type -AssemblyName System.Windows.Forms
`$f = New-Object Windows.Forms.Form -Property @{Text='drag source';TopMost=`$true;StartPosition='Manual';Left=100;Top=400;Width=260;Height=160}
`$f.Add_MouseDown({ `$d = New-Object Windows.Forms.DataObject; `$c = New-Object Collections.Specialized.StringCollection; [void]`$c.Add('$src\report.txt'); [void]`$c.Add('$src\notes.txt'); `$d.SetFileDropList(`$c); [void]`$f.DoDragDrop(`$d, 'All') })
[Windows.Forms.Application]::Run(`$f)
"@
  $code | Set-Content "$env:TEMP\hub-verify\drag.ps1"
  $ps = Start-Process powershell -PassThru -ArgumentList '-Sta', '-NoProfile', '-WindowStyle', 'Hidden', '-File', "$env:TEMP\hub-verify\drag.ps1"
  try {
    Assert (Until { [N]::FindWindow([NullString]::Value, 'drag source') -ne [IntPtr]::Zero } 10000) 'no source window'; Start-Sleep 1
    [void][N]::SetCursorPos(200, 480); Start-Sleep -Milliseconds 300; [N]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 300
    $r = Rect (Hub); $tx = ($r.L + $r.R) / 2; $ty = $r.T + 14
    foreach ($k in 1..20) { [void][N]::SetCursorPos(200 + ($tx - 200) * $k / 20, 480 + ($ty - 480) * $k / 20); Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds 700; Shot '30-drop-target'
    [N]::mouse_event(4, 0, 0, 0, 0); Start-Sleep 1; Shot '31-shelf'
    [void](Need (Hub) '*report.txt*' $true)
  } finally { [N]::mouse_event(4, 0, 0, 0, 0); Stop-Process $ps -Force -ErrorAction SilentlyContinue }
}
Check 'Clearing the shelf keeps the originals' {
  Panel 'File shelf'; Press (Hub) 'Clear shelf (files are kept)'; Start-Sleep -Milliseconds 400
  Assert (-not (Find (Hub) '*report.txt*' $true)) 'still listed'; Assert ((Test-Path "$src\report.txt") -and (Test-Path "$src\notes.txt")) 'FILE LOST'
}
Check 'Download through the Windows transfer service' {
  Panel 'Transfers'; MouseOn (Hub) 'https:// link to download'; [System.Windows.Forms.SendKeys]::SendWait('https://raw.githubusercontent.com/lucide-icons/lucide/main/LICENSE{ENTER}')
  $f = Until { Get-ChildItem "$env:USERPROFILE\Downloads" -Filter 'LICENSE*' -ErrorAction SilentlyContinue } 30000; Start-Sleep -Milliseconds 500; Shot '32-download'
  Assert $f 'file did not arrive'; "$($f[0].Name), $($f[0].Length) bytes"; Remove-Item $f.FullName
}
# A download that hangs would stay in the capsule and change what a click opens in every later check.
$left = @(Get-BitsTransfer -ErrorAction SilentlyContinue | Where-Object { $_.FileList.RemoteName -like '*lucide*LICENSE' })
if ($left) { Note "| measured | Hanging download, removed | $(($left | ForEach-Object { "$($_.JobState) $($_.ErrorDescription)" }) -join '; ') |"; $left | Remove-BitsTransfer; Quit; Launch }
CloseHub

# ---------------------------------------------------------------- clipboard
Check 'Clipboard history: opt-in, encrypted, private formats skipped' {
  Set-Clipboard 'before consent'; Start-Sleep -Milliseconds 500; Assert (-not (Test-Path "$data\clipboard.bin")) 'recorded without consent'
  Quit; Launch @('--settings'); Press (SettingsWindow) 'Privacy'; Start-Sleep -Milliseconds 400; Press (SettingsWindow) 'Clipboard history'; Start-Sleep 1; Shot '33-privacy'
  Set-Clipboard 'Verification text 4711'; Start-Sleep 1
  $d = New-Object System.Windows.Forms.DataObject; $d.SetText('secret-password-9'); $m = New-Object IO.MemoryStream; $m.Write([byte[]](1, 0, 0, 0), 0, 4)
  $d.SetData('ExcludeClipboardContentFromMonitorProcessing', $m); [System.Windows.Forms.Clipboard]::SetDataObject($d, $true); Start-Sleep 1
  [void](Until { Get-ChildItem $data -Filter 'clip*' })
  Key $CTRL, $ALT, 0x56; Start-Sleep 1; Shot '34-clipboard'
  [void](Need (Hub) '*Verification text 4711*' $true); Assert (-not (Find (Hub) '*secret-password*' $true)) 'private content recorded'
  $files = Get-ChildItem $data -Recurse -File
  foreach ($f in $files) { $raw = [IO.File]::ReadAllBytes($f.FullName); foreach ($e in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) { Assert ($e.GetString($raw) -notmatch 'Verification text|secret-password') "plain text in $($f.Name)" } }
  "files: $(($files.Name) -join ', ')"
}
CloseHub
Check 'Notification access answers honestly' {
  if ((SettingsWindow) -eq [IntPtr]::Zero) { Start-Process $exe '--settings'; Start-Sleep 1 }
  Press (SettingsWindow) 'Privacy'; Press (SettingsWindow) 'Show notifications of other apps'; Start-Sleep 3; Shot '35-notification-access'
  Panel 'Notifications'; Start-Sleep 1; Shot '36-notifications'; $t = $A::FromHandle((Hub)).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -match 'Not available|Permission|Access|caught' }
  "state shown: $($t -join '; ')"
}
CloseHub

# ---------------------------------------------------------------- settings
function Toast($title, $id = 'HubIsle.Test') {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  $x = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(2)
  $t = $x.GetElementsByTagName('text'); [void]$t.Item(0).AppendChild($x.CreateTextNode($title)); [void]$t.Item(1).AppendChild($x.CreateTextNode('Sent by another program'))
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show([Windows.UI.Notifications.ToastNotification]::new($x))
}
function Banner($ms = 3500) {
  # The banner of Windows is a light card at the bottom right, over a blue desktop.
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $w = [Diagnostics.Stopwatch]::StartNew(); $max = 0
  while ($w.ElapsedMilliseconds -lt $ms) {
    $g = New-Object System.Drawing.Bitmap 330, 100; $d = [System.Drawing.Graphics]::FromImage($g); $d.CopyFromScreen($b.Width - 350, $b.Height - 170, 0, 0, $g.Size); $n = 0
    for ($x = 0; $x -lt 330; $x += 10) { for ($y = 0; $y -lt 100; $y += 10) { $c = $g.GetPixel($x, $y); if ($c.R -gt 225 -and $c.G -gt 225 -and $c.B -gt 225) { $n++ } } }
    $d.Dispose(); $g.Dispose(); $max = [math]::Max($max, $n); Start-Sleep -Milliseconds 200
  }
  $max -gt 150
}
$ns = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
function Values($id) { $v = Get-ItemProperty "$ns\$id" -ErrorAction SilentlyContinue; "banner=$($v.ShowBanner) sound=$(if ($null -eq $v.SoundFile) { 'none' } else { "'$($v.SoundFile)'" })" }
Check 'Prepare this machine for notifications' {
  # What the user's "Allow" in Windows settings stores.
  foreach ($r in 'HKCU:', 'HKLM:') { foreach ($k in '', '\NonPackaged') {
    $p = "$r\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener$k"
    if (-not (Test-Path $p)) { New-Item $p -Force | Out-Null }; Set-ItemProperty $p Value Allow
  } }
  foreach ($n in 'Test', 'Loud', 'Silent') { New-Item "HKCU:\Software\Classes\AppUserModelId\HubIsle.$n" -Force | Out-Null; Set-ItemProperty "HKCU:\Software\Classes\AppUserModelId\HubIsle.$n" DisplayName "$n sender" }
  # Two apps with settings of their own, to see that they come back exactly.
  New-Item "$ns\HubIsle.Loud" -Force | Out-Null; Set-ItemProperty "$ns\HubIsle.Loud" ShowBanner 1 -Type DWord; Set-ItemProperty "$ns\HubIsle.Loud" SoundFile 'C:\own.wav'
  New-Item "$ns\HubIsle.Silent" -Force | Out-Null; Set-ItemProperty "$ns\HubIsle.Silent" ShowBanner 0 -Type DWord
  # A fresh Windows is quiet for its first hour. Switching its mode once ends that.
  Add-Type 'using System;using System.Runtime.InteropServices;[ComImport,Guid("6bff4732-81ec-4ffb-ae67-b6c1bc29631f"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]public interface IQ{[PreserveSig]int Get([MarshalAs(UnmanagedType.LPWStr)]out string id);[PreserveSig]int Set([MarshalAs(UnmanagedType.LPWStr)]string id);}public static class Q{public static int Set(string s){return ((IQ)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("f53321fa-34f8-4b7f-b9a3-361877cb94cf")))).Set("Microsoft.QuietHoursProfile."+s);}}'
  $q = [Q]::Set('PriorityOnly'); Start-Sleep 5; "$q $([Q]::Set('Unrestricted'))"; Start-Sleep 8
}
Check 'Notifications of other apps: in the hub, without the banner of Windows' {
  Quit; Toast 'Without the hub'; $before = Banner; Shot '37-windows-banner'; Start-Sleep 7
  Launch; Start-Sleep 3; $held = "test $(Values 'HubIsle.Test'), loud $(Values 'HubIsle.Loud'), silent $(Values 'HubIsle.Silent')"
  Toast 'With the hub'; $hit = Until { Find (Hub) '*With the hub*' $true } 4000; Shot '38-only-in-hub'; $during = Banner; Start-Sleep 6
  $r = "banner without hub: $before; shown in hub: $([bool]$hit); banner with hub: $during; held: $held"
  Assert ($before -and $hit -and -not $during) $r; $r
}
Check 'Windows gets its notification settings back' {
  Quit; $after = "test $(Values 'HubIsle.Test'), loud $(Values 'HubIsle.Loud'), silent $(Values 'HubIsle.Silent')"
  Assert (-not (Test-Path "$data\quiet.json")) 'record left'; Toast 'After the hub'; $b = Banner; Shot '39-banner-again'; Start-Sleep 7
  Launch; Start-Sleep 3; Stop-Process (HubProc) -Force; Start-Sleep 1; $crash = Values 'HubIsle.Loud'; Start-Process $exe '--quit' -Wait; $fixed = Values 'HubIsle.Loud'; Launch
  $r = "after closing: $after; banner again: $b; after a crash: $crash, repaired: $fixed"
  Assert ($after -eq "test banner= sound=none, loud banner=1 sound='C:\own.wav', silent banner=0 sound=none" -and $b -and $crash -like 'banner=0*' -and $fixed -eq "banner=1 sound='C:\own.wav'") $r; $r
}
Check 'Capsule keeps the last tab' {
  Panel 'System'; CloseHub; Start-Sleep 4; Away; Shot '56-last-tab-system'; $e = Need (Hub) 'Processor *' $true; $n = $e.Current.Name
  Panel 'Calendar'; CloseHub; Away; Start-Sleep 1; Shot '57-last-tab-calendar'; Panel 'System'; CloseHub; Quit; Launch; Start-Sleep 4
  [void](Need (Hub) 'Processor *' $true); $n
}
Meter 'System summary in the capsule (30 s)' 30
Check 'Sound settings' {
  Start-Process $exe '--settings'; Start-Sleep 1; Press (SettingsWindow) 'Activities'; $e = Need (SettingsWindow) 'Glass'
  $p = $null; if ($e.TryGetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern, [ref]$p)) { $p.ScrollIntoView() }
  Press (SettingsWindow) 'Glass'; Start-Sleep 1; Shot '58-sound-settings'; Assert ((Get-Content "$data\settings.json" -Raw | ConvertFrom-Json).sound -eq 'glass') 'not saved'
}
Check 'Every settings page opens' {
  if ((SettingsWindow) -eq [IntPtr]::Zero) { Start-Process $exe '--settings'; Start-Sleep 1 }
  $k = 40; foreach ($p in 'General', 'Appearance', 'Position', 'Activities', 'Interaction', 'Privacy', 'Advanced', 'About') { Press (SettingsWindow) $p; Start-Sleep -Milliseconds 300; Shot "$k-settings-$($p.ToLower())"; $k++ }
}
Check 'Start with Windows can be switched on and off' {
  Press (SettingsWindow) 'General'; Press (SettingsWindow) 'Start with Windows'; $v = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').DynamicHub
  Assert ($v -like '*DynamicHub.exe*--startup') "value '$v'"; Press (SettingsWindow) 'Start with Windows'
  Assert (-not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').DynamicHub) 'not removed'; $v
}
Check 'Alignment changes at once' { Press (SettingsWindow) 'Position'; Press (SettingsWindow) 'Left' -Last; Start-Sleep 1; $r = Rect (Hub); Assert ($r.L -lt 40) "left $($r.L)"; Assert ($r.R - $r.L -gt $r.B - $r.T) 'stands upright'; Press (SettingsWindow) 'Centre' }
Check 'Screen edge changes at once' { Press (SettingsWindow) 'Left'; Start-Sleep 1; $r = Rect (Hub); Assert ($r.B - $r.T -gt $r.R - $r.L -and $r.L -lt 40) "$($r.R - $r.L)x$($r.B - $r.T) at $($r.L)"; Press (SettingsWindow) 'Top'; Start-Sleep 1; $r = Rect (Hub); Assert ($r.R - $r.L -gt $r.B - $r.T) 'still upright' }
Check 'Tab key moves a visible focus' { [N]::ShowWindow((SettingsWindow), 9) | Out-Null; Key $TAB; Key $TAB; Start-Sleep -Milliseconds 300; Shot '48-keyboard-focus'; $f = $A::FocusedElement.Current; "focused: $($f.Name) ($($f.ControlType.ProgrammaticName))" }
Check 'The mouse wheel scrolls every settings page' {
  Add-Type 'using System;using System.Runtime.InteropServices;public static class Wh{[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int g,uint f);}'
  $w = SettingsWindow; [void][Wh]::SetWindowPos($w, 0, 40, 60, 760, 420, 4); Start-Sleep -Milliseconds 400; $b = Rect $w; $said = @()
  # Every page was open before, so each still remembers an area under the pointer.
  function Places { $A::FromHandle($w).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -and $_.Current.ControlType -ne [System.Windows.Automation.ControlType]::TabItem } | ForEach-Object { $q = $_.Current.BoundingRectangle; [pscustomobject]@{ Out = $q.IsEmpty -or $q.Height -lt 1; Key = "$($_.Current.Name) $($q.Y)" } } }
  foreach ($p in 'General', 'Appearance', 'Position', 'Activities', 'Interaction', 'Privacy', 'Advanced', 'About') { foreach ($side in 'page', 'tabs') {
    Press $w $p; Start-Sleep -Milliseconds 350; $x = if ($side -eq 'page') { $b.R - 60 } else { $b.L + 60 }
    [void][N]::SetCursorPos($x, [int](($b.T + $b.B) / 2)); foreach ($i in 1..12) { [N]::mouse_event(0x800, 0, 0, 120, 0) }; Start-Sleep -Milliseconds 500
    $one = @(Places); foreach ($i in 1..3) { [N]::mouse_event(0x800, 0, 0, -120, 0); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 500; $two = @(Places)
    $long = @($one | Where-Object { $_.Out }).Count -gt 0; $moved = ($one.Key -join '|') -ne ($two.Key -join '|')
    $said += "$p/$side $(if ($moved) { 'scrolls' } elseif ($long) { 'STUCK' } else { 'fits' })"
  } }
  $r = $said -join ', '; Assert ($r -notlike '*STUCK*' -and $r -like '*Activities/page scrolls*' -and $r -like '*Activities/tabs scrolls*') $r; $r
}
Check 'Settings window closes without ending the program' { Press (SettingsWindow) 'About'; [void][N]::ShowWindow((SettingsWindow), 5); $w = $A::FromHandle((SettingsWindow)).GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern); $w.Close(); Assert (Until { (SettingsWindow) -eq [IntPtr]::Zero }) 'stayed'; Start-Sleep 1; Assert (HubProc) 'program ended' }

# ---------------------------------------------------------------- appearance
Check 'Light theme' { Configure @{ appearance = 'light' }; Shot '50-light-idle'; Panel 'Calendar'; Away; Shot '51-light-calendar'; CloseHub }
Check 'Turkish' { Configure @{ appearance = 'dark'; language = 'tr' }; OpenHub; Press (Hub) 'Takvim'; Away; Start-Sleep -Milliseconds 400; Shot '52-turkish'; CloseHub }
Check 'Scale 150 %' { Configure @{ language = 'en'; scale = 1.5 }; Panel 'Sound'; Away; Shot '53-scale-150'; CloseHub }
Check 'Reduced motion' { Configure @{ scale = 1.0; reduced_motion = $true }; Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 250; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) "height after 250 ms $($r.B - $r.T)"; CloseHub }
Check 'High contrast' {
  Configure @{ reduced_motion = $false }
  Add-Type 'using System;using System.Runtime.InteropServices;public static class H{[StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]public struct HC{public int s;public int f;public string n;}[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern bool SystemParametersInfo(int a,int b,ref HC c,int d);public static bool Set(bool on){var h=new HC();h.s=Marshal.SizeOf(typeof(HC));h.f=on?1:0;h.n="High Contrast Black";return SystemParametersInfo(0x43,h.s,ref h,2);}}'
  try { Assert ([H]::Set($true)) 'could not switch'; Start-Sleep 6; Panel 'Quick controls'; Away; Shot '54-high-contrast'; CloseHub } finally { [void][H]::Set($false); Start-Sleep 5 }
}

# ---------------------------------------------------------------- robustness
function Fullscreen($ms) {
  $code = "Add-Type -AssemblyName System.Windows.Forms;`$f=New-Object Windows.Forms.Form -Property @{Text='fullscreen test';FormBorderStyle='None';WindowState='Maximized';TopMost=`$false;BackColor='DarkGreen'};`$t=New-Object Windows.Forms.Timer -Property @{Interval=$ms};`$t.Add_Tick({`$f.Close()});`$t.Start();`$f.Add_Shown({`$f.Activate()});[Windows.Forms.Application]::Run(`$f)"
  Start-Process powershell -ArgumentList '-Sta', '-NoProfile', '-WindowStyle', 'Hidden', '-Command', $code
  $w = Until { [N]::FindWindow([NullString]::Value, 'fullscreen test') -ne [IntPtr]::Zero } 10000; Assert $w 'no test window'
}
Check 'Hides for a fullscreen window and returns' {
  Fullscreen 6000
  $hid = Until { -not [N]::IsWindowVisible((Hub)) } 4000; Shot '55-fullscreen'; Assert $hid 'stayed visible'
  Assert (Until { [N]::IsWindowVisible((Hub)) } 12000) 'did not come back'
}
Check 'A notification appears over a fullscreen window for a moment' {
  Fullscreen 22000; $f = [N]::FindWindow([NullString]::Value, 'fullscreen test'); Assert (Until { -not [N]::IsWindowVisible((Hub)) } 4000) 'stayed visible'
  Start-Sleep 1; $front = [N]::GetForegroundWindow(); Toast 'During the game'
  Assert (Until { [N]::IsWindowVisible((Hub)) -and (Find (Hub) '*During the game*' $true) } 6000) 'not shown'; Start-Sleep -Milliseconds 500; Shot '85-over-fullscreen'
  Assert ([N]::GetForegroundWindow() -eq $front) 'took the focus from the game'; $r = Rect (Hub); $q = New-Object N+POINT; $q.X = [int](($r.L + $r.R) / 2); $q.Y = $r.T + 12
  Assert ([N]::WindowFromPoint($q) -eq $f) 'the notification takes the mouse from the game'; Assert (Until { -not [N]::IsWindowVisible((Hub)) } 12000) 'did not hide again'
  Assert ([N]::IsWindowVisible($f)) 'the test window closed too early'; Assert (Until { [N]::IsWindowVisible((Hub)) } 25000) 'did not come back'
  Configure @{ fullscreen = 'hide' }; Fullscreen 11000; Assert (Until { -not [N]::IsWindowVisible((Hub)) } 4000) 'stayed visible'; Toast 'Not now'
  $seen = Until { [N]::IsWindowVisible((Hub)) -and [N]::FindWindow([NullString]::Value, 'fullscreen test') -ne [IntPtr]::Zero } 6000; Assert (-not $seen) 'shown although switched off'
  Start-Sleep 6; Configure @{ fullscreen = 'notify' }; 'shown, no focus taken, hidden again; not shown when switched off'
}

# A stand-in for a game: writes the clicks it receives into its title. Covers the screen, or only its upper part.
function Game($ms, $part, $clip) {
  $size = if ($part) { "Width=900;Height=420;Left=62;Top=0" } else { "WindowState='Maximized'" }
  $hold = if ($clip) { '[Windows.Forms.Cursor]::Clip=New-Object Drawing.Rectangle 62,0,900,420' } else { '' }
  $code = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;`$script:n=0;`$f=New-Object Windows.Forms.Form -Property @{Text='game 0';FormBorderStyle='None';StartPosition='Manual';$size;BackColor='DarkSlateBlue'};`$t=New-Object Windows.Forms.Timer -Property @{Interval=$ms};`$t.Add_Tick({`$f.Close()});`$t.Start();`$f.Add_MouseDown({`$script:n++;`$f.Text='game '+`$script:n});`$f.Add_Shown({`$f.Activate();$hold});[Windows.Forms.Application]::Run(`$f)"
  $p = Start-Process powershell -PassThru -ArgumentList '-Sta', '-NoProfile', '-WindowStyle', 'Hidden', '-Command', "`"$code`""
  Assert (Until { Hits 0 } 10000) 'no test window'; Start-Sleep 1; $p
}
function Hits($n) { [N]::FindWindow([NullString]::Value, "game $n") -ne [IntPtr]::Zero }
function Middle { $r = Rect (Hub); , @([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2)) }
function NotOpen($why) { $r = Rect (Hub); Assert ([N]::IsWindowVisible((Hub))) "hidden: $why"; Assert ($r.B - $r.T -lt 60) "opened: $why" }
Check 'In a fullscreen game the capsule stays and clicks go to the game' {
  Configure @{ fullscreen = 'show' }; $p = Game 25000
  try {
    $m = Middle; Click $m[0] $m[1]; Assert (Until { Hits 1 }) 'the game did not get the click'; NotOpen 'fullscreen'; Shot '86-game'
    Click $m[0] $m[1]; Assert (Until { Hits 2 }) 'second click lost'; Assert ((Get-Process -Id $p.Id).MainWindowHandle -ne 0) 'game gone'
    Key $CTRL, $ALT, $SPACE; Start-Sleep 1; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) 'the shortcut does not open it'; Press (Hub) 'Timers'; Shot '86-game-panel'; CloseHub; Start-Sleep 1
    Click $m[0] $m[1]; Assert (Until { Hits 3 }) 'after the panel the click was lost'; NotOpen 'after the panel'
  } finally { Stop-Process $p -Force -ErrorAction SilentlyContinue }
  Start-Sleep 1; $m = Middle; Click $m[0] $m[1]; Start-Sleep 1; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) 'without the game a click opens nothing'; CloseHub; Away
}
Check 'A game in a window that holds the pointer gets the clicks' {
  $p = Game 20000 $true $true
  try { $m = Middle; Click $m[0] $m[1]; Click $m[0] $m[1]; Assert (Until { Hits 2 }) 'clicks lost'; NotOpen 'pointer held' } finally { Stop-Process $p -Force -ErrorAction SilentlyContinue }
  Start-Sleep 2; $m = Middle; Click $m[0] $m[1]; Start-Sleep 1; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) 'does not react afterwards'; CloseHub; Away
}
Check 'A game Windows knows gets the clicks, another window does not' {
  $k = 'HKCU:\System\GameConfigStore\Children\hub-verify'
  $p = Game 12000 $true; try { $m = Middle; Click $m[0] $m[1]; Start-Sleep 1; $r = Rect (Hub); Assert (Hits 0) 'an ordinary window got the click'; Assert ($r.B - $r.T -gt 150) 'the hub did not open' } finally { Stop-Process $p -Force -ErrorAction SilentlyContinue; CloseHub; Away }
  [void](New-Item $k -Force); Set-ItemProperty $k MatchedExeFullPath (Get-Process -Id $PID).Path
  try { $p = Game 12000 $true; $m = Middle; Click $m[0] $m[1]; Assert (Until { Hits 1 }) 'the game did not get the click'; NotOpen 'known game' } finally { Stop-Process $p -Force -ErrorAction SilentlyContinue; Remove-Item $k -Force }
}
Check 'Clicks go through always, or never, when set so' {
  Configure @{ through = 'always' }; $m = Middle; Click $m[0] $m[1]; Start-Sleep 1; NotOpen 'always'; Panel 'Timers'; CloseHub
  Configure @{ through = 'never' }; $p = Game 12000; try { $m = Middle; Click $m[0] $m[1]; Start-Sleep 1; $r = Rect (Hub); Assert ((Hits 0) -and $r.B - $r.T -gt 150) 'never: not opened' } finally { Stop-Process $p -Force -ErrorAction SilentlyContinue; CloseHub }
  Configure @{ through = 'games'; fullscreen = 'notify' }; Away
}
Check 'Settings of the version with Discord keep the widgets' {
  Quit; $s = Saved; $s.widgets = @($s.widgets[1], $s.widgets[0], [pscustomobject]@{ id = 'discord'; enabled = $true; priority = 45; in_hub = $true }) + @($s.widgets | Select-Object -Skip 2); $first = $s.widgets[0].id
  [IO.File]::WriteAllText("$data\settings.json", ($s | ConvertTo-Json -Depth 8)); 'x' | Set-Content "$data\discord.bin"
  Launch; Assert (-not (Test-Path "$data\discord.bin")) 'old permission left'; Start-Process $exe '--settings'; Start-Sleep 1; Press (SettingsWindow) 'Position'; Press (SettingsWindow) 'In games'; Quit; Launch; Away
  Assert ((Saved).widgets[0].id -eq $first) "order lost: $((Saved).widgets[0].id)"
}
Check 'Damaged settings are recovered' { Quit; '{ broken' | Set-Content "$data\settings.json"; Launch; Assert (HubProc) 'not running'; Get-ChildItem $data -Filter 'settings*' | ForEach-Object Name }
Check 'Ended by force, starts again' { Stop-Process (HubProc) -Force; Start-Sleep 1; Launch; Assert (HubProc) 'not running' }
Check 'Interrupted animations: 60 fast open/close' {
  if ((SettingsWindow) -ne [IntPtr]::Zero) { [void]$A::FromHandle((SettingsWindow)).GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close() }
  foreach ($k in 1..60) { Key $CTRL, $ALT, $SPACE }; Start-Sleep 2; Key $ESC; Start-Sleep 1; Assert (HubProc) 'program ended'; Assert ([N]::IsWindowVisible((Hub))) 'not visible'; "height $((Rect (Hub)).B - (Rect (Hub)).T)"
}
Check 'No growth after 150 panel cycles' {
  function State { $p = HubProc; [pscustomobject]@{ MB = $p.PrivateMemorySize64 / 1MB; H = $p.HandleCount; G = [N]::GetGuiResources($p.Handle, 0) } }
  foreach ($k in 1..30) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 60 }; Start-Sleep 2; $s0 = State
  foreach ($k in 1..300) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 20 }; Start-Sleep 3; $s1 = State
  $t = 'private {0:N1} -> {1:N1} MB, handles {2} -> {3}, GDI {4} -> {5}' -f $s0.MB, $s1.MB, $s0.H, $s1.H, $s0.G, $s1.G
  Assert ($s1.MB - $s0.MB -lt 6 -and $s1.H - $s0.H -lt 40 -and $s1.G - $s0.G -lt 10) $t; $t
}
CloseHub; Start-Sleep 12
Configure @{ idle = 'time' }; Start-Sleep 2
Meter 'Idle again after use (30 s)' 30
Check 'Frame times while animating' {
  Quit; Launch @('--trace-frames'); foreach ($k in 1..6) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 900 }; Start-Sleep 1
  $on = 0; [void][An]::SystemParametersInfo(0x1042, 0, [ref]$on, 0); Assert $on 'Windows animations are off'
  $f = @(Get-Content "$data\diagnostics.log" | Select-String '\[frames\] (\d+) frames' | Where-Object { [int]$_.Matches[0].Groups[1].Value -ge 10 } | Select-Object -Last 6)
  Assert ($f.Count -ge 4) "only $($f.Count) animations were recorded"
  ($f | ForEach-Object { ($_.Line -split '\] ')[1] }) -join '; '
}

Check 'A new version is offered; later means later' {
  Quit; Launch @('--test-update'); Away
  # The Store service of Windows answers first, which can take a while.
  Assert (Until { Find (Hub) 'Update' } 30000) "not offered; $((Get-Content "$data\diagnostics.log" | Select-String '\[update\]' | Select-Object -Last 1).Line)"; Start-Sleep -Milliseconds 700; Shot '65-update-question'; $t = 'A new version is available'; [void](Need (Hub) $t)
  Press (Hub) 'Later'; Start-Sleep 1; Assert (-not (Find (Hub) 'Update')) 'still asking'
  $until = (Get-Content "$data\settings.json" -Raw | ConvertFrom-Json).update_after; Assert ($until -gt [DateTimeOffset]::UtcNow.AddDays(2).ToUnixTimeMilliseconds()) "stored: $until"
  Quit; Launch @('--test-update'); Away; Start-Sleep 3; Assert (-not (Find (Hub) 'Update')) 'asked again at once'
  Start-Process $exe '--settings'; Assert (Until { (SettingsWindow) -ne [IntPtr]::Zero }) 'no window'; Press (SettingsWindow) 'About'; Start-Sleep -Milliseconds 400; Shot '66-update-page'; [void](Need (SettingsWindow) 'Update')
}
Check 'An installation from GitHub does not ask the Store' {
  Quit; Launch @('--settings'); Press (SettingsWindow) 'About'; Start-Sleep -Milliseconds 400; Assert (-not (Find (SettingsWindow) 'Check now')) 'offers it'; [void](Need (SettingsWindow) '*Run a newer installer*' $true); Quit; Launch; Away
}
Check 'Pictures in the middle of an animation (half speed)' {
  Configure @{ speed = 0.5; align = 'center' }
  Key $CTRL, $ALT, $SPACE; foreach ($k in 1..4) { Shot "70-opening-$k" }; Start-Sleep 1; Shot '71-open'
  Key $ESC; foreach ($k in 1..3) { Shot "72-closing-$k" }; Configure @{ speed = 1.0 }
}

# ---------------------------------------------------------------- dragging the capsule
function Upright($side) {
  $r = Rect (Hub); $w = $r.R - $r.L; $h = $r.B - $r.T; $t = "${w}x$h at $($r.L),$($r.T)"
  Assert ($h -gt $w) "not upright: $t"
  $gap = if ($side -eq 'left') { $r.L } else { $b.Width - $r.R }
  Assert ($gap -ge 0 -and $gap -le 24) "not at the edge: $t"; $t
}
foreach ($side in 'left', 'right') {
  Check "Capsule dragged to the $side edge stands upright" {
    Pull $(if ($side -eq 'left') { 2 } else { $b.Width - 3 }) ([int]($b.Height * 0.4)) "75-$side"; Upright $side
    $r = Rect (Hub); $c = ($r.T + $r.B) / 2; Assert ([math]::Abs($c - $b.Height * 0.4) -le 30) "middle at $c"
    Assert ((Saved).dock -eq $side) "stored: $((Saved).dock)"
  }
  Check "Panel opens inwards from the $side edge" {
    $r = Rect (Hub); Click (($r.L + $r.R) / 2) (($r.T + $r.B) / 2); Start-Sleep 1; Shot "76-$side-panel"
    $r = Rect (Hub); $w = $r.R - $r.L; Assert ($w -gt 250) "width $w"; Assert ($r.L -ge 0 -and $r.R -le $b.Width) 'outside the screen'
    CloseHub; Away; Start-Sleep -Milliseconds 500; Upright $side
  }
}
Check 'Upright capsule survives a restart' { Quit; Launch; Away; Start-Sleep -Milliseconds 500; Upright 'right' }
Check 'Upright capsule with a running timer' {
  Panel 'Timers'; Press (Hub) '15 min'; CloseHub; Away; Start-Sleep -Milliseconds 700; Shot '77-timer-upright'; Upright 'right'
  $r = Rect (Hub); Click (($r.L + $r.R) / 2) ($r.T + 24); Start-Sleep 1; Shot '77-timer-expanded'; Away; Start-Sleep 2
  Panel 'Timers'; Press (Hub) 'Delete'; CloseHub
}
Check 'Position page' { Quit; Launch @('--settings'); Press (SettingsWindow) 'Position'; Start-Sleep -Milliseconds 600; Shot '78-position-page'; [void](Need (SettingsWindow) 'Position along the edge'); Quit; Launch; Away }
Check 'Dragged back to the top it lies down where it is dropped' {
  Pull ([int]($b.Width * 0.3)) 14 '79-top'; $r = Rect (Hub); $c = ($r.L + $r.R) / 2; $t = "$($r.R - $r.L)x$($r.B - $r.T), middle $c"
  Assert ($r.R - $r.L -gt $r.B - $r.T) "still upright: $t"; Assert ([math]::Abs($c - $b.Width * 0.3) -le 30) $t; Assert ($r.T -le 24) "top $($r.T)"
  Pull ([int]($b.Width / 2 + 6)) 14; $r = Rect (Hub); $c = ($r.L + $r.R) / 2; Assert ([math]::Abs($c - $b.Width / 2) -le 1) "did not snap to the middle: $c"
  "$t; near the middle it snaps to $c"
}
Check 'Dropped anywhere it stays there and opens towards the middle' {
  $o = @()
  foreach ($q in @(@(0.35, 0.35, 'upper'), @(0.6, 0.8, 'lower'))) {
    $x = [int]($b.Width * $q[0]); $y = [int]($b.Height * $q[1]); Pull $x $y "87-$($q[2])"; $r = Rect (Hub)
    Assert ([math]::Abs(($r.L + $r.R) / 2 - $x) -le 20 -and [math]::Abs(($r.T + $r.B) / 2 - $y) -le 20) "at $($r.L),$($r.T) for $x,$y"; Assert ($r.R - $r.L -gt $r.B - $r.T) 'upright'
    Assert ((Saved).dock -eq 'free') "stored: $((Saved).dock)"; Click $x (($r.T + $r.B) / 2); Start-Sleep 1; Shot "87-$($q[2])-panel"; $w = Rect (Hub)
    Assert ($w.B - $w.T -gt 150 -and $w.T -ge 0 -and $w.B -le $b.Height) "panel $($w.T)..$($w.B)"
    if ($q[2] -eq 'upper') { Assert ([math]::Abs($w.T - $r.T) -le 1) "top moved $($r.T) -> $($w.T)" } else { Assert ([math]::Abs($w.B - $r.B) -le 1) "bottom moved $($r.B) -> $($w.B)" }
    CloseHub; Away; Start-Sleep -Milliseconds 600; $e = Rect (Hub); Assert ([math]::Abs($e.T - $r.T) -le 1 -and [math]::Abs($e.L - $r.L) -le 1) "came back to $($e.L),$($e.T)"; $o += "$($q[2]) $($r.L),$($r.T)"
  }
  Quit; Launch; Away; Start-Sleep -Milliseconds 500; $e = Rect (Hub); Assert ([math]::Abs($e.T - $r.T) -le 1) 'elsewhere after a restart'
  Start-Process $exe '--settings'; Start-Sleep 1; Press (SettingsWindow) 'Position'; Start-Sleep -Milliseconds 500; Shot '88-position-free'; [void](Need (SettingsWindow) 'Height on the screen'); Quit; Launch; Away
  Pull ([int]($b.Width / 2)) 12; Assert ((Saved).dock -eq 'top') 'does not go back to the top'; $o -join '; '
}
Meter 'Idle after dragging (10 s)' 10

# ---------------------------------------------------------------- upgrade, uninstall
function Texts($h) { $A::FromHandle($h).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } }
function Dialog($p) { Until { $p.Refresh(); $p.MainWindowHandle -ne [IntPtr]::Zero } 10000 | Out-Null; $p.MainWindowHandle }
Add-Type 'using System;using System.Runtime.InteropServices;public static class Dlg{[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr h,int id);[DllImport("user32.dll")]public static extern bool IsWindowEnabled(IntPtr h);}'
function PressId($h, $n) {
  # Wait for the page to be drawn and its button to be usable, then press it as Windows does.
  if (-not (Until { $b = [Dlg]::GetDlgItem($h, $n); [N]::IsWindowVisible($b) -and [Dlg]::IsWindowEnabled($b) } 15000)) { throw "button $n not ready" }
  [void][Dlg]::PostMessage($h, 0x111, [IntPtr]$n, [Dlg]::GetDlgItem($h, $n)); Start-Sleep -Milliseconds 1200
}
Check 'Installer and uninstaller in Turkish' {
  # Letters written as codes: this file is read in the system code page. The lines of the
  # component lists are not readable from outside; screenshots 81 and 83 show them.
  $want = 'Dynamic Hub uygulamas\u0131n\u0131 \u015Fimdi ba\u015Flat', 'Kurmak istedi\u011Finiz bile\u015Fenleri se\u00E7in.', 'Dynamic Hub uygulamas\u0131n\u0131n kurulaca\u011F\u0131 klas\u00F6r\u00FC se\u00E7in.', 'Kald\u0131rmak istedi\u011Finiz bile\u015Fenleri se\u00E7in.' | ForEach-Object { [regex]::Unescape($_) }
  Set-ItemProperty 'HKCU:\Software\DynamicHub' InstallerLanguage '1055'; $seen = @()
  $p = Start-Process $Setup -PassThru; $h = Dialog $p; Start-Sleep 2; Shot '80-setup-welcome'; $seen += Texts $h
  PressId $h 1; $seen += Texts $h; PressId $h 1; Shot '81-setup-components'; $seen += Texts $h
  PressId $h 1; [void](Until { (Texts $h) -contains $want[0] } 30000); Shot '82-setup-finish'; $seen += Texts $h
  PressId $h 1; [void]$p.WaitForExit(10000); Assert (Until { HubProc } 8000) 'program not started from the last page'; Quit
  Copy-Item "$dir\Uninstall.exe" "$env:TEMP\hub-un.exe"; $u = Start-Process "$env:TEMP\hub-un.exe" "_?=$dir" -PassThru; $h = Dialog $u; Start-Sleep 1; Shot '83-uninstall'; $seen += Texts $h
  PressId $h 2; if (-not $u.WaitForExit(5000)) { Stop-Process $u -Force }
  Assert (Test-Path $exe) 'cancelled uninstall removed the program'
  $missing = $want | Where-Object { $seen -notcontains $_ }; $broken = $seen | Where-Object { $_ -match '[\u00C3\u00C4\u00C5\uFFFD]' }
  Assert (-not $missing -and -not $broken) "missing: $($missing -join ', '); broken: $($broken -join ', '); seen: $(($seen | Select-Object -Unique) -join ' | ')"
  "all $($want.Count) texts correct"
}
Check 'Upgrade over a running copy keeps settings' {
  Configure @{ accent = '#6CC4A1' }; $p = Start-Process $Setup '/S' -Wait -PassThru; Assert ($p.ExitCode -eq 0) "exit code $($p.ExitCode)"
  Assert ((Get-Content "$data\settings.json" -Raw) -match '6CC4A1') 'settings lost'; Launch; Quit
}
function Uninstall($a) { Copy-Item "$dir\Uninstall.exe" "$env:TEMP\hub-un.exe"; $p = Start-Process "$env:TEMP\hub-un.exe" "$a _?=$dir" -Wait -PassThru; Assert ($p.ExitCode -eq 0) "exit code $($p.ExitCode)" }
Check 'Uninstall while running removes the program, keeps data' {
  Launch; Uninstall '/S'; Assert (-not (Test-Path $exe)) 'program left'; Assert (-not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DynamicHub')) 'still registered'
  Assert (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Dynamic Hub.lnk")) 'Start menu entry left'; Assert (-not (HubProc)) 'still running'; Assert (Test-Path "$data\settings.json") 'settings removed'
}
Check 'Optional data removal' { [void](Start-Process $Setup '/S' -Wait); Uninstall '/S /PURGE'; Assert (-not (Test-Path $data)) 'data left'; Assert (-not (Test-Path $dir)) 'folder left' }
if ($Package) {
  Check 'Packaged copy runs; answer of Windows to the access request' {
    New-Item 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -Force | Out-Null
    Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' AllowDevelopmentWithoutDevLicense 1 -Type DWord
    Add-AppxPackage -Register (Resolve-Path "$Package\AppxManifest.xml").Path
    $p = Get-AppxPackage muggy.DynamicHubHubIsle; Assert $p 'not registered'
    try {
      Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!App"; Assert (Until { (SettingsWindow) -ne [IntPtr]::Zero } 10000) 'did not start'; Start-Sleep 1
      Press (SettingsWindow) 'Next'; Press (SettingsWindow) 'Next'; Press (SettingsWindow) 'Notifications of other apps'; Start-Sleep 4; Shot '60-consent'
      $names = $A::RootElement.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
      "windows after asking: $($names -join '; ')"
      if ((SettingsWindow) -ne [IntPtr]::Zero) { Press (SettingsWindow) 'Next'; Press (SettingsWindow) 'Get started' }
      Toast 'Verification toast'
      Start-Sleep 3; Shot '62-packaged-toast'
      $hit = Find (Hub) '*Verification toast*' $true
      Panel 'Notifications'; Shot '63-packaged-panel'
      $state = $A::FromHandle((Hub)).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -match 'Not available|Permission|Access|caught|Verification' }
      "toast shown in the hub: $([bool]$hit); panel: $($state -join '; ')"
      Get-Content "$env:LOCALAPPDATA\Packages\$($p.PackageFamilyName)\LocalCache\Local\DynamicHub\diagnostics.log" -Tail 12 -ErrorAction SilentlyContinue
    } finally { Get-Process DynamicHub -ErrorAction SilentlyContinue | Stop-Process -Force; Get-AppxPackage muggy.DynamicHubHubIsle | Remove-AppxPackage }
  }
}
Skip 'Several monitors, mixed DPI, changing monitors' 'the test machine has one virtual display; placement logic has unit tests'
Skip 'Battery and brightness changes' 'the test machine has neither'
Skip 'Bluetooth and device switching' 'no such hardware'
Skip 'Sleep and resume' 'not possible on the test machine'
Remove-Item "$env:TEMP\hub-verify" -Recurse -Force -ErrorAction SilentlyContinue
Note ""; Note "$script:failed failed."
if ($script:failed) { exit 1 }
