# Takes the screenshots of the README from the preview mode of the app (sample data, no network).
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out, [string[]]$Only)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Shot {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
  public delegate bool Each(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Each f, IntPtr p);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  // The window of one download: visible, of this process, and not the main window.
  public static IntPtr Second(int pid) { IntPtr found = IntPtr.Zero;
    EnumWindows((h, p) => { int id; GetWindowThreadProcessId(h, out id); var s = new System.Text.StringBuilder(300); GetWindowText(h, s, 300);
      if (id == pid && IsWindowVisible(h) && s.Length > 0 && s.ToString() != "Pro Internet Manager") { found = h; return false; } return true; }, IntPtr.Zero);
    return found; }
  // The main window: the largest visible one with the name of the app. MainWindowHandle can be a helper window.
  public static IntPtr Main(int pid) { IntPtr found = IntPtr.Zero; int most = 0;
    EnumWindows((h, p) => { int id; GetWindowThreadProcessId(h, out id); var s = new System.Text.StringBuilder(300); GetWindowText(h, s, 300); Rect r;
      if (id == pid && IsWindowVisible(h) && s.ToString() == "Pro Internet Manager" && GetWindowRect(h, out r) && (r.R - r.L) * (r.B - r.T) > most) { found = h; most = (r.R - r.L) * (r.B - r.T); } return true; }, IntPtr.Zero);
    return found; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device; public short Spec, Driver, Size, Extra; public int Fields, X, Y, Orientation, Output;
    public short Color, Duplex, YRes, TT, Collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form; public short Log; public int Bits, W, H, Flags, Hz, A, B, C, D, E, F, G, I; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool EnumDisplaySettings(string d, int n, ref Mode m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int ChangeDisplaySettings(ref Mode m, int flags);
  public static string Bigger() { var best = new Mode(); var m = new Mode(); m.Size = (short)Marshal.SizeOf(m);
    for (int i = 0; EnumDisplaySettings(null, i, ref m); i++) if (m.W <= 1920 && m.H <= 1200 && m.W * m.H > best.W * best.H) best = m;
    return best.W + "x" + best.H + " result " + ChangeDisplaySettings(ref best, 0); }
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out Rect r, int s);
}
'@
[Shot]::SetProcessDPIAware() | Out-Null
"Screen: $([Shot]::Bigger())"; Start-Sleep 3
New-Item -ItemType Directory -Force $Out | Out-Null
# The first start is slower and not used.
$shots = [ordered]@{
  'warm-up' = ''
  'main-pro-lime' = ''; 'theme-midnight' = '--theme=midnight'; 'theme-graphite' = '--theme=graphite'; 'theme-azeroth' = '--theme=azeroth'
  'options-general' = '--options=general'; 'options-connection' = '--options=connection'; 'options-browser-bridge' = '--options=firefox'
  'help-updates' = '--updates'; 'update-available' = '--demo-update-prompt'; 'updated' = '--demo-updated'
  'selection' = '--demo-select'; 'refresh-address' = '--demo-refresh'; 'import-links' = '--demo-import'
  'options-scheduler' = '--options=scheduler --after-queue=sleep'
  'torrents' = '--torrents'; 'torrent-add' = '--demo-torrent=add'; 'options-torrents' = '--torrents --options=torrents'; 'file-browser' = '--demo-files'
  'download-window' = '--demo-window=progress'; 'checksum' = '--demo-window=checksum'
}
foreach ($name in $shots.Keys) {
  if ($Only -and $name -ne 'warm-up' -and $name -notin $Only) { continue }
  $p = Start-Process $Exe "--demo `"--folder=D:\Downloads`" $($shots[$name])" -PassThru
  foreach ($i in 1..40) { Start-Sleep -Milliseconds 500; if ([Shot]::Main($p.Id) -ne 0) { break } }
  if ($shots[$name] -like '*--demo-window=*') {
    Start-Sleep 4; $h = [Shot]::Second($p.Id); if ($h -eq 0) { throw "No download window for $name" }
    [Shot]::SetWindowPos($h, [IntPtr](-1), 60, 60, 0, 0, 1) | Out-Null   # keep its size
  } else {
    # Again: right after the start the app can still place its window itself.
    foreach ($i in 1..3) {
      $h = [Shot]::Main($p.Id); if ($h -eq 0) { throw "No main window for $name" }
      [Shot]::SetWindowPos($h, [IntPtr](-1), 10, 10, 1296, 843, 0) | Out-Null; Start-Sleep 2
    }
  }
  [Shot]::SetForegroundWindow($h) | Out-Null; [Shot]::SetCursorPos(1, 1) | Out-Null
  Start-Sleep 4
  $r = New-Object Shot+Rect; [Shot]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null
  $b = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose()
  Stop-Process -Id $p.Id -Force
  if ($name -eq 'warm-up') { Remove-Item "$Out\$name.png"; continue }
  "$name $((Get-Item "$Out\$name.png").Length)"
}
