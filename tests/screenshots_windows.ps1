# Takes the screenshots of the README from the preview mode of the app (sample data, no network).
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Shot {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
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
}
foreach ($name in $shots.Keys) {
  $p = Start-Process $Exe "--demo `"--folder=D:\Downloads`" $($shots[$name])" -PassThru
  foreach ($i in 1..40) { Start-Sleep -Milliseconds 500; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
  $h = $p.MainWindowHandle
  [Shot]::SetWindowPos($h, [IntPtr](-1), 10, 10, 1296, 843, 0) | Out-Null; [Shot]::SetForegroundWindow($h) | Out-Null; [Shot]::SetCursorPos(1, 1) | Out-Null
  Start-Sleep 4
  $r = New-Object Shot+Rect; [Shot]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null
  $b = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose()
  Stop-Process -Id $p.Id -Force
  if ($name -eq 'warm-up') { Remove-Item "$Out\$name.png"; continue }
  "$name $((Get-Item "$Out\$name.png").Length)"
}
