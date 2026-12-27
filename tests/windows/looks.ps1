# The looks of the hub. Run by verify.ps1 -Looks, whose functions it uses.
$art = "$env:TEMP\hub-art.png"
$i = New-Object System.Drawing.Bitmap 300, 300; $g = [System.Drawing.Graphics]::FromImage($i)
$g.Clear([System.Drawing.Color]::FromArgb(232, 112, 90)); $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(40, 130, 125))), 0, 150, 300, 150)
$g.FillEllipse((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 217, 168))), 190, 40, 70, 70); $g.Dispose(); $i.Save($art); $i.Dispose()
Assert $MediaHelper 'no helper given'
$script:player = $null
function Music($on) {
  if ($on) { $script:player = Start-Process $MediaHelper "`"$art`"" -PassThru -WindowStyle Hidden; Assert (Until { Find (Hub) '*Verification tone*' $true } 12000) 'no music'; Start-Sleep 1 }
  elseif ($script:player) { Stop-Process $script:player -Force -ErrorAction SilentlyContinue; $script:player = $null; Start-Sleep 2 }
}
# Colour on the screen, as red, green, blue.
function Pixel($x, $y) { $i = New-Object System.Drawing.Bitmap 1, 1; $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen([int]$x, [int]$y, 0, 0, $i.Size); $c = $i.GetPixel(0, 0); $g.Dispose(); $i.Dispose(); , @($c.R, $c.G, $c.B) }
function Dark($c) { ($c | Measure-Object -Maximum).Maximum -lt 40 }
function Mid { $r = Rect (Hub); , @([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2)) }
function OfHub($x, $y) { $p = New-Object N+POINT; $p.X = $x; $p.Y = $y; [N]::WindowFromPoint($p) -eq (Hub) }
function Seen($name) { $e = Need (Hub) $name $true; $q = $e.Current.BoundingRectangle; , @([int]($q.X + $q.Width / 2), [int]($q.Y + $q.Height / 2), [int]$q.Width) }

Check 'The looks can be chosen in the settings' {
  Quit; Launch @('--settings'); Press (SettingsWindow) 'Appearance'; Start-Sleep -Milliseconds 500; Shot '00-settings'
  $o = foreach ($l in @('Notch', 'notch'), @('Notch + artwork', 'notch_cover'), @('Bubbles', 'bubbles'), @('Artwork', 'cover'), @('Classic', 'classic')) {
    Press (SettingsWindow) $l[0]; Start-Sleep -Milliseconds 900; Shot "01-chosen-$($l[1])"; Assert ((Saved).look -eq $l[1]) "stored: $((Saved).look) for $($l[0])"; $l[1]
  }
  Quit; Launch; Away; $o -join ', '
}
foreach ($look in 'classic', 'notch', 'notch_cover', 'bubbles', 'cover') {
  Check "Look ${look}: every state" {
    Configure @{ look = $look; last_tab = $null; dock = 'top'; along = 0.5 }; Start-Sleep 1; Shot "10-$look-1-idle"; $r = Rect (Hub); $o = "idle $($r.R - $r.L)x$($r.B - $r.T) at $($r.L),$($r.T)"
    Music $true; Away; Start-Sleep 1; Shot "10-$look-2-music"
    $m = Mid; Click $m[0] $m[1]; Start-Sleep 1; [void](Need (Hub) 'Pause'); Shot "10-$look-3-expanded"
    Panel 'Media'; Away; Start-Sleep 1; Shot "10-$look-4-panel"; CloseHub; Away
    $o
  }
  Check "Look ${look}: at the top it hangs where it should" {
    $m = Mid; Assert ([math]::Abs((Seen '*Verification tone*')[0] - $b.Width / 2) -le 30 -or $look -eq 'bubbles') 'not in the middle'
    $r = Rect (Hub)
    if ($look -like 'notch*') { Assert ($r.T -eq 0) "top $($r.T)"; Assert (OfHub $m[0] 0) 'gap at the edge' } else { Assert ($r.T -eq 8) "top $($r.T)" }
    "window $($r.R - $r.L)x$($r.B - $r.T) at $($r.L),$($r.T)"
  }
  if ($look -in 'cover', 'notch_cover') {
    Check "Look ${look}: colours of the artwork, only while music shows" {
      $e = Seen '*Verification tone*'; $r = Rect (Hub); $x0 = if ($look -eq 'cover') { $r.L + 48 } else { $r.L + 22 }; $y = $r.B - 6
      $l = Pixel $x0 $y; $z = Pixel ($r.R - 50) $y; Assert ($l[0] -gt $l[2] + 20) "left $($l -join ',')"; Assert ($z[2] -gt $z[0] + 15) "right $($z -join ',')"
      Panel 'Timers'; Away; Start-Sleep 1; $r = Rect (Hub); $p = Pixel ($r.L + 30) ($r.B - 30); Assert (Dark $p) "timers: $($p -join ',')"; CloseHub; Away
      "left $($l -join ','), right $($z -join ',')"
    }
  }
  # A timer comes before the music, which moves to the side.
  Check "Look ${look}: timer beside the music" {
    Panel 'Timers'; Press (Hub) '15 min'; Start-Sleep -Milliseconds 300; Shot "10-$look-5-timers"; CloseHub; Away; Start-Sleep 1; Shot "10-$look-6-music-timer"
    [void](Need (Hub) '*Timer*' $true)
  }
  if ($look -eq 'bubbles') {
    Check 'Bubbles: each has its place, opens its panel, gaps let clicks through' {
      $t = Seen '*Verification tone*'; $c = Seen 'Processor*'
      Assert ($c[0] -lt $b.Width / 2 -and $t[0] -gt $b.Width / 2) 'wrong sides'; Assert (OfHub $t[0] $t[1]) 'bubble missing'
      Assert (-not (OfHub ($t[0] - $t[2] / 2 - 4) $t[1])) 'the gap holds the mouse'
      Click $t[0] $t[1]; Start-Sleep 1; [void](Need (Hub) 'Pause'); Shot '11-bubbles-media'
      MouseOn (Hub) 'Timers'; Start-Sleep 1; Shot '11-bubbles-tab'; [void](Need (Hub) 'Minutes'); CloseHub; Away; Start-Sleep 1
      Click $c[0] $c[1]; Start-Sleep 2; Shot '11-bubbles-system'; [void](Need (Hub) '*GB*' $true); CloseHub; Away
      "processor at $($c[0]), music at $($t[0])"
    }
  }
  Check "Look ${look}: sides, anywhere and back" {
    # The capsule sums up the tab used last; after the timers it shows the activity.
    CloseHub; Panel 'Timers'; CloseHub; Away; $n = $b.Width; $o = @()
    foreach ($q in @('left', 2, 0.45), @('right', ($n - 3), 0.45), @('free', ($n * 0.4), 0.5), @('low', ($n * 0.5), 0.85), @('top', ($n / 2), 0.0)) {
      $y = [int]($b.Height * $q[2]); $from = Seen 'Show activity'
      # Held at the capsule, not at the middle of the window with its bubbles.
      [void][N]::SetCursorPos($from[0], $from[1]); Start-Sleep -Milliseconds 150; [N]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60
      foreach ($k in 1..25) { [void][N]::SetCursorPos($from[0] + ($q[1] - $from[0]) * $k / 25, $from[1] + ($y - $from[1]) * $k / 25); Start-Sleep -Milliseconds 16 }
      Start-Sleep -Milliseconds 400; Shot "20-$look-$($q[0])-held"; [N]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 300; Away; Start-Sleep 1; Shot "20-$look-$($q[0])"
      $r = Rect (Hub); $w = $(if ($q[0] -eq 'low') { 'free' } else { $q[0] }); Assert ((Saved).dock -eq $w) "$($q[0]) stored as $((Saved).dock)"
      Assert ($r.L -ge 0 -and $r.T -ge 0 -and $r.R -le $n -and $r.B -le $b.Height) "$($q[0]) leaves the screen: $($r.L),$($r.T),$($r.R),$($r.B)"
      if ($q[0] -eq 'top') { $c = Seen 'Show activity'; Assert ([math]::Abs($c[0] - $n / 2) -le 30) "back at the top at $($c[0])" }
      if ($look -like 'notch*') { if ($q[0] -eq 'left') { Assert ($r.L -eq 0) "left $($r.L)" }; if ($q[0] -eq 'right') { Assert ($r.R -eq $n) "right $($r.R)" }; if ($q[0] -eq 'top') { Assert ($r.T -eq 0) "top $($r.T)" } }
      OpenHub; Away; Start-Sleep 1; Shot "20-$look-$($q[0])-panel"; $r = Rect (Hub); Assert ($r.B - $r.T -gt 150) 'no panel'
      Assert ($r.L -ge 0 -and $r.T -ge 0 -and $r.R -le $n -and $r.B -le $b.Height) "$($q[0]): panel leaves the screen"; CloseHub; Away; Start-Sleep -Milliseconds 400; $o += "$($q[0]) $($r.L),$($r.T)"
    }
    $o -join '; '
  }
  Panel 'Timers'; Press (Hub) 'Delete'; CloseHub; Away
  if ($look -in 'bubbles', 'cover') { Start-Sleep 5; Meter "Look ${look}, music playing (15 s)" 15 }
  Music $false
  if ($look -ne 'classic') { Start-Sleep 5; Meter "Look ${look}, idle (15 s)" 15 }
}
Check 'Notification, light theme and high contrast in the new looks' {
  foreach ($look in 'notch', 'bubbles') {
    Configure @{ look = $look; appearance = 'light' }; Panel 'Timers'; MouseOn (Hub) 'Minutes'; [System.Windows.Forms.SendKeys]::SendWait('0:04{ENTER}'); Start-Sleep -Milliseconds 500; Shot "30-$look-light"; CloseHub; Away
    Assert (Until { Find (Hub) '*is done*' $true } 9000) 'no notification'; Start-Sleep -Milliseconds 500; Shot "31-$look-notification"; Start-Sleep 6
  }
  Configure @{ look = 'classic'; appearance = 'dark' }
}
Check 'Frame times of the notch and the bubbles' {
  $o = foreach ($look in 'classic', 'notch', 'bubbles', 'cover') {
    Quit; $s = Saved; $s.look = $look; [IO.File]::WriteAllText("$data\settings.json", ($s | ConvertTo-Json -Depth 8)); Launch @('--trace-frames'); foreach ($i in 1..6) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 900 }; Start-Sleep 1
    "${look}: " + ((Get-Content "$data\diagnostics.log" | Select-String 'frames in' | Select-Object -Last 2 | ForEach-Object { $_.Line -replace '.*?(\d+ frames)', '$1' }) -join ' / ')
  }
  $o -join '; '
}
Check 'No growth after changing looks and opening 60 times' {
  $p = HubProc; $a = $p.PrivateMemorySize64 / 1MB; $h = $p.HandleCount; $d = [N]::GetGuiResources($p.Handle, 0)
  foreach ($i in 1..60) { Key $CTRL, $ALT, $SPACE; Start-Sleep -Milliseconds 120; Key $ESC }
  Start-Sleep 3; $p.Refresh(); $e = $p.PrivateMemorySize64 / 1MB; $d2 = [N]::GetGuiResources($p.Handle, 0); Assert ($e - $a -lt 8 -and $d2 - $d -lt 6) "private $a -> $e, GDI $d -> $d2"; "private $([math]::Round($a, 1)) -> $([math]::Round($e, 1)) MB, handles $h -> $($p.HandleCount), GDI $d -> $d2"
}
Quit
