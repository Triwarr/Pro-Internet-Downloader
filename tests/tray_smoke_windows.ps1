# Starts the app hidden in the tray, sends it a download like the browser extension does, and
# checks that it stays alive, opens a progress window and saves the right file.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string[] Titles(uint pid) {
    var r = new List<string>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(300); GetWindowText(h, s, 300); if (s.Length > 0) r.Add(s.ToString()); }
      return true; }, IntPtr.Zero);
    return r.ToArray();
  }
}
"@
$log = Join-Path $env:APPDATA 'Pro Internet Downloader\logs\pim.log'
$want = (python "$PSScriptRoot\slow_server.py" --sha256).Trim()
Remove-Item (Join-Path $env:USERPROFILE 'Downloads\smoke*.bin') -Force -ErrorAction SilentlyContinue
$server = Start-Process python "`"$PSScriptRoot\slow_server.py`"" -PassThru
$app = Start-Process $Exe '--minimized' -PassThru
try {
  Start-Sleep 12
  if ($app.HasExited) { throw 'The app exited before the download started' }
  $idle = [Win]::Titles($app.Id); "Visible while idle: $($idle -join ' | ')"
  Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{"url":"http://127.0.0.1:8765/smoke.bin"}' http://127.0.0.1:18500/add | Out-Null
  $seen = $false; $done = $false
  foreach ($i in 1..40) {
    Start-Sleep 1
    if ($app.HasExited) { throw 'The app crashed during the download' }
    $t = [Win]::Titles($app.Id)
    if ($t -match 'smoke\.bin') { if (-not $seen) { "Progress window: $($t -join ' | ')" }; $seen = $true }
    if ($t -match 'Download complete') { "Finished: $($t -join ' | ')"; $done = $true; break }
  }
  if (-not $seen) { throw 'No progress window appeared' }
  if (-not $done) { throw 'No "Download complete" window appeared' }
  if ($idle -match '^Pro Internet Manager') { throw 'The main window was not hidden, so this did not test the tray' }
  $got = (Get-FileHash (Join-Path $env:USERPROFILE 'Downloads\smoke.bin') -Algorithm SHA256).Hash.ToLower()
  if ($got -ne $want) { throw "Wrong file: $got, expected $want" }
  'OK'
} finally {
  if (Test-Path $log) { '--- pim.log'; Get-Content $log -Tail 40 }
  foreach ($p in $app, $server) { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
}
