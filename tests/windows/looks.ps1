# Pictures for the Store page and the README. Dot-sourced by verify.ps1 -Looks.
$src = (Resolve-Path "$PSScriptRoot\..\..\shots").Path
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DM { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string n; public ushort sv, dv, size, extra; public uint fields; public int x, y; public uint o, fo; public short c, d, yr, tt, co; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string f; public ushort lp; public uint bpp, w, h, fl, hz, a, b, m, t, r1, r2, pw, ph; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int i, ref DM m);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DM m, int f);
  public static int Size(uint w, uint h) { var m = new DM(); m.size = (ushort)Marshal.SizeOf(typeof(DM)); EnumDisplaySettings(null, -1, ref m); m.w = w; m.h = h; m.fields = 0x180000; return ChangeDisplaySettings(ref m, 0); }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool SystemParametersInfo(int a, int b, string v, int f);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
$text = @{}; foreach ($l in [IO.File]::ReadAllLines((Resolve-Path "$PSScriptRoot\..\..\crates\core\src\strings.txt"), [Text.Encoding]::UTF8)) { if ($l -match '^(\S+) = (.*?) \| (.*)$') { $text[$Matches[1]] = @($Matches[2], $Matches[3]); if (-not $text["=$($Matches[2])"]) { $text["=$($Matches[2])"] = @($Matches[2], $Matches[3]) } } }
function T($k) { $text[$k][$n] }
function Back($name) { [void][D]::SystemParametersInfo(20, 0, "$src\bg-$name.png", 3); Start-Sleep -Milliseconds 1500 }
function Take($name) { foreach ($i in 1..5) { $d = [N]::FindWindow('#32770', [NullString]::Value); if ($d -eq [IntPtr]::Zero) { break }; [void][D]::PostMessage($d, 0x10, 0, 0); Start-Sleep -Milliseconds 300 }; Away; Start-Sleep -Milliseconds 900; Shot "$lang-$name" }
function Music($on) {
  if ($on) { $song = @(@('Night Drive', 'Coastline'), @("Gece Yolculu$([char]0x11F)u", "K$([char]0x131)y$([char]0x131)"))[$n]; $script:player = Start-Process $MediaHelper "`"$src\cover.png`" `"$($song[0])`" `"$($song[1])`"" -PassThru -WindowStyle Hidden; Assert (Until { Find (Hub) "*$($song[0])*" $true } 12000) 'no music'; Start-Sleep 1 }
  elseif ($script:player) { Stop-Process $script:player -Force -ErrorAction SilentlyContinue; $script:player = $null; Start-Sleep 2 }
}
function Timer($time, $label) { Panel (T 'widget.timers'); MouseOn (Hub) (T 'timer.length'); [System.Windows.Forms.SendKeys]::SendWait($time); MouseOn (Hub) (T 'timer.label'); [System.Windows.Forms.SendKeys]::SendWait($label); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep -Milliseconds 500 }
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' HideIcons 1
"display $([D]::Size(1920, 1080))"; Start-Sleep 2; Stop-Process -Name explorer -Force; Start-Sleep 6
$z = 1.7
foreach ($n in 0, 1) {
  $lang = ('en', 'tr')[$n]; $tea = ('Tea', "$([char]0xC7)ay")[$n]; $script:player = $null
  $base = @{ language = $lang; scale = $z; dock = 'top'; align = 'center'; offset_x = 0; appearance = 'dark'; look = 'classic'; last_tab = $null }
  Check "$lang looks" {
    Back 'iris'
    foreach ($l in 'classic', 'notch', 'notch_cover', 'bubbles', 'cover') { $base.look = $l; $base.last_tab = $null; Configure $base; Music $true; Take "look-$l"; if ($l -eq 'notch_cover') { Back 'dusk'; Panel (T 'widget.media'); Take 'media'; CloseHub; Back 'iris' }; if ($l -eq 'cover') { Panel (T 'widget.media'); Take 'media-cover'; CloseHub }; Music $false }
  }
  Check "$lang bubbles" { Back 'sea'; $base.look = 'bubbles'; Configure $base; Music $true; Timer '12' $tea; Take 'bubbles-panel'; CloseHub; Take 'bubbles' }
  Check "$lang side" {  Back 'sand'; $base.dock = 'left'; $base.look = 'bubbles'; Configure $base; Start-Sleep 1; Take 'side'; $base.look = 'notch'; Configure $base; Take 'side-notch'; Panel (T 'widget.timers'); Press (Hub) (T 'delete'); CloseHub }
  Music $false; $base.dock = 'top'
  Check "$lang notification" { Back 'sky'; $base.look = 'classic'; Configure $base; Timer '0:04' $tea; CloseHub; Away; $msg = "*$((T 'timer.done') -replace '\{\}', $tea)*"; Assert (Until { Find (Hub) $msg $true } 9000) 'no notification'; Take 'notification'; Start-Sleep 6 }
  Check "$lang system" { Back 'sky'; Panel (T 'widget.system'); Away; Start-Sleep 25; Take 'system'; CloseHub; Take 'system-capsule' }
  Check "$lang calendar" { Back 'dusk'; $base.appearance = 'light'; $base.look = 'notch'; Configure $base; Panel (T 'widget.calendar'); Take 'calendar'; CloseHub; $base.appearance = 'dark' }
  Check "$lang settings" { Back 'iris'; $base.scale = 1.0; $base.look = 'notch'; Quit; Configure $base; Quit; Launch @('--settings'); Start-Sleep 1; Press (SettingsWindow) (T '=Appearance'); Take 'settings'; $r = Rect (SettingsWindow); "$($r.L),$($r.T),$($r.R),$($r.B)"; $base.scale = $z; Quit; Launch }
}
Quit
