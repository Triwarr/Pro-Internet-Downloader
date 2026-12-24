# Tests the finished Windows release: in-app patch from the previous version, upgrade with the new
# Setup, a tray download with the installed app, uninstall, and the portable zip.
param([Parameter(Mandatory)][string]$Dist, [Parameter(Mandatory)][string]$PreviousSetup, [Parameter(Mandatory)][string]$Version, [string]$From = '0.2.5')
$ErrorActionPreference = 'Stop'
$Dist = (Resolve-Path $Dist).Path; $PreviousSetup = (Resolve-Path $PreviousSetup).Path
$Dir = 'C:\pim test'; $Exe = "$Dir\Pro Internet Manager.exe"
$Log = Join-Path $env:APPDATA 'Pro Internet Manager\logs\pim.log'
function Run($file, $arguments, $what) {
  $p = Start-Process $file $arguments -PassThru; $null = $p.Handle
  if (-not $p.WaitForExit(240000)) { $p.Kill(); throw "$what did not finish" }
  if ($p.ExitCode -ne 0) { if (Test-Path C:\setup.log) { Get-Content C:\setup.log -Tail 40 }; if (Test-Path $Log) { Get-Content $Log -Tail 20 }; throw "$what failed with exit code $($p.ExitCode)" }
  "OK: $what"
}
function Probe($file, $want) {
  Run $file '--version-probe' "start $file"
  # Up to 0.4.0 the data folder had another name.
  $source = if ([version]$want -lt [version]'0.5.0') { $Log.Replace('Pro Internet Manager\logs', 'Pro Internet Downloader\logs') } else { $Log }
  $line = Select-String -Path $source -Pattern 'Version probe:' | Select-Object -Last 1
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
if (Test-Path "$env:APPDATA\Pro Internet Downloader") { throw 'The old data folder is still there' }
if (-not (Select-String -Path $Log -Pattern "Pro Internet Manager $([regex]::Escape($From)) at" -Quiet)) { throw 'The old log was not taken over' }
if (-not (Select-String -Path "$Dir\chromium-extension\background.js" -Pattern 'appWaitsForLink' -Quiet)) { throw 'The browser extension was not updated' }
'OK: data folder renamed, extension updated'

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

# The real check on GitHub, then a complete update from a fake releases list.
function Check($arguments) {
  $n = if (Test-Path $Log) { (Get-Content $Log).Count } else { 0 }
  $p = Start-Process $Exe $arguments -PassThru; $null = $p.Handle
  if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'The update check did not finish' }
  Start-Sleep 8
  Get-Content $Log | Select-Object -Skip $n
}
$out = Check '--check-update-selftest'; $out | Select-String 'version source|RESULT'
if (-not ($out -match 'RESULT: (up to date|update available)')) { throw 'The update check on GitHub failed' }
Copy-Item $Exe C:\installed.exe
$key = & python "$PSScriptRoot\fake_releases.py" --key
foreach ($mode in 'bad', 'forged', 'unsigned', 'good') {
  $fake = Start-Process python "`"$PSScriptRoot\fake_releases.py`" C:\installed.exe `"Pro Internet Manager.exe`" 8766 $mode" -PassThru -RedirectStandardOutput C:\fake.txt
  try {
    Start-Sleep 6
    $out = Check "`"--check-update-selftest=http://127.0.0.1:8766/releases`" --test-update-key=$key --apply"; $out
  } finally { Stop-Process -Id $fake.Id -Force }
  $now = (Get-FileHash $Exe).Hash
  if ($mode -ne 'good') {
    if ($now -ne $want -or -not ($out -match 'DOWNLOAD: FAILED')) { throw "An update was not refused: $mode" }
    "OK: $mode update refused"
  } else {
    if ($now -ne (Get-Content C:\fake.txt -First 1).Trim()) { throw 'The update was not installed' }
    if (-not ($out -match 'Updater: restarted')) { throw 'The app was not restarted' }
    'OK: updated from a releases list and restarted'
  }
}

Run "$Dir\Uninstall.exe" '/silent /log=C:\setup.log' 'uninstall'
foreach ($i in 1..20) { if (-not (Test-Path $Exe)) { break }; Start-Sleep 1 }
if (Test-Path $Exe) { throw 'The app is still there after uninstalling' }
Expand-Archive "$Dist\ProInternetManager-$Version-portable.zip" C:\pimportable -Force
Probe "C:\pimportable\ProInternetManager-$Version-portable\Pro Internet Manager.exe" $Version
'ALL OK'
