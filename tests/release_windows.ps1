# Tests the finished Windows release: in-app patch from the previous version, upgrade with the new
# Setup, a tray download with the installed app, uninstall, and the portable zip.
param([Parameter(Mandatory)][string]$Dist, [Parameter(Mandatory)][string]$PreviousSetup, [Parameter(Mandatory)][string]$Version, [string]$From = '0.2.5')
$ErrorActionPreference = 'Stop'
$Dist = (Resolve-Path $Dist).Path; $PreviousSetup = (Resolve-Path $PreviousSetup).Path
$Dir = 'C:\pim test'; $Exe = "$Dir\Pro Internet Manager.exe"
$Log = Join-Path $env:APPDATA 'Pro Internet Downloader\logs\pim.log'
function Run($file, $arguments, $what) {
  $p = Start-Process $file $arguments -PassThru; $null = $p.Handle
  if (-not $p.WaitForExit(240000)) { $p.Kill(); throw "$what did not finish" }
  if ($p.ExitCode -ne 0) { if (Test-Path C:\setup.log) { Get-Content C:\setup.log -Tail 40 }; if (Test-Path $Log) { Get-Content $Log -Tail 20 }; throw "$what failed with exit code $($p.ExitCode)" }
  "OK: $what"
}
function Probe($file, $want) {
  Run $file '--version-probe' "start $file"
  $line = Select-String -Path $Log -Pattern 'Version probe:' | Select-Object -Last 1
  if ($line.Line -notmatch [regex]::Escape("Pro Internet Manager $want at")) { throw "Wrong version: $($line.Line)" }
  "OK: version $want"
}
$zip = "$Dist\ProInternetManager-$Version-patch.zip"
$tmp = Join-Path $env:TEMP 'pimpatch'; Expand-Archive $zip $tmp -Force
$want = (Get-FileHash "$tmp\Pro Internet Manager.exe").Hash

Run $PreviousSetup "/silent /log=C:\setup.log `"/dir=$Dir`"" "install $From"
Probe $Exe $From
Copy-Item $Exe "$env:TEMP\pim-updater-test.exe" -Force
Run "$env:TEMP\pim-updater-test.exe" "`"--apply-update=$zip`" `"--target=$Dir`" `"--exe-name=Pro Internet Manager.exe`" --from-version=$From" "patch $From -> $Version with the $From updater"
if ((Get-FileHash $Exe).Hash -ne $want) { throw 'The patched exe is not the new exe' }
Probe $Exe $Version

Run $PreviousSetup "/silent /log=C:\setup.log `"/dir=$Dir`"" "go back to $From"
Probe $Exe $From
Run "$Dist\ProInternetManager-$Version-Setup.exe" "/silent /log=C:\setup.log `"/dir=$Dir`"" "upgrade with the $Version Setup"
Probe $Exe $Version
if ((Get-FileHash $Exe).Hash -ne $want) { throw 'The installed exe is not the new exe' }
foreach ($f in 'ffmpeg.exe', 'yt-dlp.exe', 'deno.exe', 'Uninstall.exe', 'chromium-extension\manifest.json') { if (-not (Test-Path "$Dir\$f")) { throw "Missing after install: $f" } }
& "$Dir\ffmpeg.exe" -version | Select-Object -First 1
"yt-dlp $(& "$Dir\yt-dlp.exe" --version)"
& "$Dir\deno.exe" --version | Select-Object -First 1
& "$PSScriptRoot\tray_smoke_windows.ps1" -Exe $Exe

Run "$Dir\Uninstall.exe" '/silent /log=C:\setup.log' 'uninstall'
foreach ($i in 1..20) { if (-not (Test-Path $Exe)) { break }; Start-Sleep 1 }
if (Test-Path $Exe) { throw 'The app is still there after uninstalling' }
Expand-Archive "$Dist\ProInternetManager-$Version-portable.zip" C:\pimportable -Force
Probe "C:\pimportable\ProInternetManager-$Version-portable\Pro Internet Manager.exe" $Version
'ALL OK'
