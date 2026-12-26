<#
  Plays the part of the Discord client for verify.ps1: answers on its local pipe as the
  documentation describes. Writes every request to a file. Needs no account and no network.
#>
param([Parameter(Mandatory)][string]$Log, [int]$Seconds = 240)
$until = (Get-Date).AddSeconds($Seconds)
$utf = New-Object System.Text.UTF8Encoding $false
[IO.File]::WriteAllText($Log, '')
$mute = 'false'; $deaf = 'false'; $share = 'false'; $id = ''; $scopes = ''
function Send($json, $op = 1) {
  $b = $utf.GetBytes($json); $f = [BitConverter]::GetBytes([int]$op) + [BitConverter]::GetBytes([int]$b.Length) + $b
  $p.Write($f, 0, $f.Length); $p.Flush()
}
function Take($n) {
  $b = New-Object byte[] $n; $at = 0
  while ($at -lt $n) { $g = $p.Read($b, $at, $n - $at); if (-not $g) { throw 'closed' }; $at += $g }
  , $b
}
function Person($i, $name, $quiet) {
  $pic = 'null'; if ([int]$i -le 4) { $pic = '"pic' + $i + '"' }
  "{`"voice_state`":{`"mute`":false,`"deaf`":false,`"self_mute`":$quiet,`"self_deaf`":false,`"suppress`":false},`"user`":{`"id`":`"$i`",`"username`":`"user$i`",`"avatar`":$pic},`"nick`":`"$name`",`"volume`":100,`"mute`":false}"
}
$names = 'Me', 'Mia', 'Ada', 'Bora', 'Can', 'Deniz', 'Ece', 'Fuat', 'Zeki'
$people = (1..9 | ForEach-Object { $quiet = 'false'; if ($_ -eq 3) { $quiet = 'true' }; Person $_ $names[$_ - 1] $quiet }) -join ','
while ((Get-Date) -lt $until) {
  $p = New-Object System.IO.Pipes.NamedPipeServerStream 'discord-ipc-0', 'InOut', 1, 'Byte', 'None'
  try {
    $p.WaitForConnection()
    while ($true) {
      $h = Take 8; $op = [BitConverter]::ToInt32($h, 0); $text = $utf.GetString((Take ([BitConverter]::ToInt32($h, 4)))); $r = $text | ConvertFrom-Json
      [IO.File]::AppendAllText($Log, "$text`r`n")
      if ($op -eq 0) { $id = $r.client_id; Send '{"cmd":"DISPATCH","evt":"READY","data":{"v":1,"config":{},"user":{"id":"1","username":"me"}}}'; Send '{}' 3; continue }
      if ($op -ne 1) { continue }
      $c = $r.cmd; $head = "`"cmd`":`"$c`",`"nonce`":`"$($r.nonce)`""
      switch ($c) {
        'AUTHORIZE' {
          # An application whose number ends in 9 may not control screen sharing.
          if ($id -like '*9' -and ($r.args.scopes -join ' ') -like '*screenshare*') { Send "{$head,`"evt`":`"ERROR`",`"data`":{`"code`":5000,`"message`":`"OAuth2 Error: invalid_scope`"}}" }
          else { $scopes = ($r.args.scopes | ForEach-Object { "`"$_`"" }) -join ','; Send "{$head,`"evt`":null,`"data`":{`"code`":`"abc`"}}" }
        }
        'AUTHENTICATE' {
          if ($r.args.access_token -eq 'test') { Send "{$head,`"evt`":null,`"data`":{`"scopes`":[$scopes],`"user`":{`"id`":`"1`"}}}" }
          else { Send "{$head,`"evt`":`"ERROR`",`"data`":{`"code`":4009,`"message`":`"Invalid access token`"}}" }
        }
        { $_ -like '*VOICE_SETTINGS' } {
          if ($null -ne $r.args.mute) { $mute = "$($r.args.mute)".ToLower() }; if ($null -ne $r.args.deaf) { $deaf = "$($r.args.deaf)".ToLower() }
          Send "{$head,`"evt`":null,`"data`":{`"mute`":$mute,`"deaf`":$deaf}}"
        }
        'GET_SELECTED_VOICE_CHANNEL' { Send "{$head,`"evt`":null,`"data`":{`"id`":`"77`",`"name`":`"Lounge`",`"voice_states`":[$people]}}" }
        'GET_SOUNDBOARD_SOUNDS' { Send "{$head,`"evt`":null,`"data`":[{`"sound_id`":`"1`",`"guild_id`":`"0`",`"name`":`"quack`"},{`"sound_id`":`"2`",`"guild_id`":`"0`",`"name`":`"airhorn`"},{`"sound_id`":`"3`",`"guild_id`":`"5`",`"name`":`"golf clap`"},{`"sound_id`":`"4`",`"guild_id`":`"5`",`"name`":`"cricket`"}]}" }
        'PLAY_SOUNDBOARD_SOUND' {
          Send "{$head,`"evt`":null,`"data`":null}"
          Send '{"cmd":"DISPATCH","evt":"NOTIFICATION_CREATE","data":{"channel_id":"5","icon_url":"","title":"Mia (#general)","body":"Are you coming?"}}'
        }
        'TOGGLE_SCREENSHARE' { $share = if ($share -eq 'true') { 'false' } else { 'true' }; Send "{$head,`"evt`":null,`"data`":null}"; Send "{`"cmd`":`"DISPATCH`",`"evt`":`"SCREENSHARE_STATE_UPDATE`",`"data`":{`"active`":$share}}" }
        'SELECT_VOICE_CHANNEL' { Send "{$head,`"evt`":null,`"data`":null}"; Send '{"cmd":"DISPATCH","evt":"VOICE_CHANNEL_SELECT","data":{"channel_id":null,"guild_id":null}}' }
        'SUBSCRIBE' {
          Send "{$head,`"evt`":null,`"data`":{`"evt`":`"$($r.evt)`"}}"
          if ($r.evt -eq 'SPEAKING_START') { Send '{"cmd":"DISPATCH","evt":"SPEAKING_START","data":{"user_id":"2","channel_id":"77"}}' }
        }
        default { Send "{$head,`"evt`":null,`"data`":null}" }
      }
    }
  } catch { } finally { $p.Dispose() }
}
