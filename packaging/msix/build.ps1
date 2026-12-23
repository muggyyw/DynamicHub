<#
  Builds dist\DynamicHub-<version>.msix (unsigned) from a release executable.
  Sign before distributing:
    signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\DynamicHub-1.1.1.msix
#>
param([Parameter(Mandatory)][string]$Exe, [string]$Out = 'dist')
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\..\.."
$v = (Select-String "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$stage = "$Out\msix"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $Exe "$stage\DynamicHub.exe"
Copy-Item "$root\THIRD-PARTY-NOTICES.md", "$root\assets\LICENSE-lucide.txt" $stage
(Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw) -replace 'Version="1\.0\.0\.0"', "Version=`"$v.0`"" | Set-Content "$stage\AppxManifest.xml" -Encoding utf8
Add-Type -AssemblyName System.Drawing
$logo = [Drawing.Image]::FromFile("$root\assets\logo.png")
foreach ($s in 44, 150) {
  $b = New-Object Drawing.Bitmap $s, $s
  $g = [Drawing.Graphics]::FromImage($b); $g.InterpolationMode = 'HighQualityBicubic'; $g.DrawImage($logo, 0, 0, $s, $s); $g.Dispose()
  $b.Save("$((Resolve-Path $stage).Path)\logo$s.png"); $b.Dispose()
}
$logo.Dispose()
$tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName | Select-Object -Last 1
if (-not $tool) { throw 'makeappx.exe not found: install the Windows SDK' }
& $tool.FullName pack /o /d $stage /p "$Out\DynamicHub-$v.msix"
if ($LASTEXITCODE) { throw 'packing failed' }
