# Builds the complete Windows release into installer\dist: Setup.exe, portable zip, full zip and
# patch zip (in-app update). Used by .github/workflows/release.yml.
# Needs: the built app, and the previous official Setup.exe (for the tools and the background).
param([Parameter(Mandatory)][string]$AppExe, [Parameter(Mandatory)][string]$PreviousSetup, [string]$From = '0.2.5')
$ErrorActionPreference = 'Stop'
$S = $PSScriptRoot
$Root = Split-Path $S
$Version = [regex]::Match((Get-Content "$Root\app\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
if ((Get-Content "$S\InstallerPIM.cs" -Raw) -notmatch [regex]::Escape("Version = `"$Version`"")) { throw "InstallerPIM.cs is not at version $Version" }
$Main = 'Pro Internet Manager.exe'
Add-Type -AssemblyName System.IO.Compression.FileSystem

# 1. Tools and background picture from the previous official installer
$old = "$S\_work\previous"
if (Test-Path $old) { Remove-Item $old -Recurse -Force }
New-Item -ItemType Directory -Force $old, "$S\payload-src", "$S\dist" | Out-Null
$asm = [Reflection.Assembly]::LoadFile((Resolve-Path $PreviousSetup).Path)
foreach ($r in @(@('payload.zip', "$S\_work\previous.zip"), @('bg_upscaler.jpg', "$S\assets\background.jpg"))) {
  $in = $asm.GetManifestResourceStream($r[0]); if (-not $in) { throw "$($r[0]) not found in the previous Setup" }
  $out = [IO.File]::Create($r[1]); $in.CopyTo($out); $out.Close(); $in.Close()
}
[IO.Compression.ZipFile]::ExtractToDirectory("$S\_work\previous.zip", $old)
foreach ($f in 'ffmpeg.exe', 'yt-dlp.exe', 'deno.exe', 'FFMPEG-NOTICE.txt', 'YT-DLP-NOTICE.txt') { Copy-Item "$old\$f" "$S\payload-src\$f" -Force }

# 2. Setup
$env:PIM_APP_EXE = (Resolve-Path $AppExe).Path
& "$S\build.ps1"
Copy-Item "$S\Pro Internet Manager Setup.exe" "$S\dist\ProInternetManager-$Version-Setup.exe" -Force

# 3. Zips
$notes = Get-Content "$Root\app\patchnotes.txt" -Raw
$new = [regex]::Match($notes, "(?s)Version $([regex]::Escape($Version))\r?\n(.*?)\r?\n\r?\nVersion ").Groups[1].Value
if (-not $new) { throw "No patch notes for $Version" }
function Pack($kind, $folder, $files) {
  $dir = "$S\_work\$kind"; if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
  $in = if ($folder) { "$dir\$folder" } else { $dir }
  New-Item -ItemType Directory -Force $in | Out-Null
  foreach ($f in $files.GetEnumerator()) {
    if ($f.Value -is [string] -and (Test-Path $f.Value -PathType Leaf)) { Copy-Item $f.Value "$in\$($f.Key)" }
    else { [IO.File]::WriteAllText("$in\$($f.Key)", $f.Value.Text) }
  }
  $zip = "$S\dist\ProInternetManager-$Version-$kind.zip"; if (Test-Path $zip) { Remove-Item $zip }
  [IO.Compression.ZipFile]::CreateFromDirectory($dir, $zip, [IO.Compression.CompressionLevel]::Optimal, $false)
}
$P = "$S\payload"
$common = [ordered]@{ $Main = "$P\$Main"; 'patchnotes.txt' = "$Root\app\patchnotes.txt"; 'LICENSE.txt' = "$Root\LICENSE"; 'FFMPEG-NOTICE.txt' = "$P\FFMPEG-NOTICE.txt"; 'YT-DLP-NOTICE.txt' = "$P\YT-DLP-NOTICE.txt" }
$portable = [ordered]@{}; $full = [ordered]@{}
foreach ($k in $common.Keys) { $portable[$k] = $common[$k]; $full[$k] = $common[$k] }
foreach ($f in 'yt-dlp.exe', 'deno.exe', 'ffmpeg.exe') { $portable[$f] = "$P\$f" }
$portable['README.txt'] = @{ Text = (Get-Content "$S\README-portable.txt" -Raw).Replace('{VERSION}', $Version).Replace('{NEW}', $new) }
Pack 'portable' "ProInternetManager-$Version-portable" $portable
$full['README.txt'] = @{ Text = (Get-Content "$S\README-full.txt" -Raw).Replace('{VERSION}', $Version).Replace('{NEW}', $new) }
Pack 'full' "ProInternetManager-$Version" $full
# The in-app update: the app and the browser extension
$update = [ordered]@{ $Main = "$P\$Main" }
Get-ChildItem "$Root\extensions\chromium" -File | ForEach-Object { $update["chromium-extension/$($_.Name)"] = $_.FullName }
$list = foreach ($f in $update.GetEnumerator()) { [ordered]@{ path = $f.Key; role = $(if ($f.Key -eq $Main) { 'main' } else { 'file' }); size = (Get-Item $f.Value).Length; sha256 = (Get-FileHash $f.Value).Hash.ToLower() } }
$manifest = [ordered]@{ product = 'Pro Internet Manager'; version = $Version; from = $From; files = @($list) } | ConvertTo-Json -Depth 4
$zip = "$S\dist\ProInternetManager-$Version-patch.zip"; if (Test-Path $zip) { Remove-Item $zip }
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
$entry = $archive.CreateEntry('pim-patch.json').Open(); $bytes = [Text.Encoding]::UTF8.GetBytes($manifest); $entry.Write($bytes, 0, $bytes.Length); $entry.Close()
foreach ($f in $update.GetEnumerator()) { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.Value, $f.Key, 'Optimal') | Out-Null }
$archive.Dispose()

$sums = Get-ChildItem "$S\dist" -File | Where-Object Name -ne 'SHA256SUMS.txt' | ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText("$S\dist\SHA256SUMS.txt", ($sums -join "`n") + "`n")
$sums
