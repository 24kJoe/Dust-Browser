# Sends real keys to the browser under test, and only while its window is really in front.
# Reads one request per line: "keys <SendKeys text>", "click" (Ctrl+click in the middle), "drag <x y> <right down>" (from the window's inside corner), "minimize", "raise" or "front".
param([int]$ProcessId)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Front {
  public struct RECT { public int L, T, R, B; }
  public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint how);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static string Describe(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(200); GetClassName(h, s, 200); RECT r; GetWindowRect(h, out r); string n = "?"; try { n = System.Diagnostics.Process.GetProcessById((int)p).ProcessName; } catch {} return n + " " + s + " " + h + " [" + r.L + "," + r.T + "," + r.R + "," + r.B + "]"; }
  public static uint Owner() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  public static string Class() { var s = new StringBuilder(200); GetClassName(GetForegroundWindow(), s, 200); return s.ToString(); }
}
'@
[void][Front]::SetProcessDPIAware()
$none = [UIntPtr]::Zero
$names = @{ TAB = 9; ENTER = 13; ESC = 27; PGUP = 33; PGDN = 34; END = 35; HOME = 36; LEFT = 37; UP = 38; RIGHT = 39; DOWN = 40; DEL = 46; '+' = 187; ',' = 188; '-' = 189 }
foreach ($i in 1..12) { $names["F$i"] = 111 + $i }
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $what, $text = $line -split ' ', 2
  if ($what -eq 'front') { "$([Front]::Class())"; continue }
  if ($what -eq 'minimize') { [void][Front]::ShowWindow((Get-Process -Id $ProcessId).MainWindowHandle, 6); Start-Sleep -Milliseconds 500; 'sent'; continue }
  if ($what -eq 'raise') {
    $window = (Get-Process -Id $ProcessId).MainWindowHandle
    if ([Front]::Owner() -ne $ProcessId) { [void][Front]::ShowWindow($window, 6); [void][Front]::ShowWindow($window, 9); [void][Front]::SetForegroundWindow($window); Start-Sleep -Milliseconds 500 }
    if ([Front]::Owner() -eq $ProcessId) { 'sent' } else { "not in front: $((Get-Process -Id ([Front]::Owner())).ProcessName) $([Front]::Class())" }; continue
  }
  if ([Front]::Owner() -ne $ProcessId) { "not in front: $((Get-Process -Id ([Front]::Owner())).ProcessName) $([Front]::Class())"; continue }
  if ($what -eq 'keys') {
    # Shortcuts are pressed as real keys: with a layout such as Arabic, SendKeys would send letters as text instead.
    if ($text -cmatch '^([+^%]*)(?:\{(.+)\}|(.))$') {
      $with = $Matches[1]; $name = "$($Matches[2])$($Matches[3])".ToUpper()
      $held = @(); if ($with.Contains('^')) { $held += 17 }; if ($with.Contains('+')) { $held += 16 }; if ($with.Contains('%')) { $held += 18 }
      $key = if ($names.ContainsKey($name)) { $names[$name] } else { [int][char]$name }
      $far = if ($key -ge 33 -and $key -le 46) { 1 } else { 0 }
      foreach ($k in $held) { [Front]::keybd_event($k, 0, 0, $none) }
      [Front]::keybd_event($key, 0, $far, $none); Start-Sleep -Milliseconds 30; [Front]::keybd_event($key, 0, $far + 2, $none)
      foreach ($k in $held) { [Front]::keybd_event($k, 0, 2, $none) }
    } else { [Windows.Forms.SendKeys]::SendWait($text) }
    'sent'; continue
  }
  if ($what -eq 'drag') {
    $n = -split $text | ForEach-Object { [int]$_ }
    $hwnd = [Front]::GetForegroundWindow(); $p = New-Object Front+POINT; [void][Front]::ClientToScreen($hwnd, [ref]$p); $p.X += $n[0]; $p.Y += $n[1]
    if ([Front]::GetAncestor([Front]::WindowFromPoint($p), 2) -ne $hwnd) { "covered at $($p.X),$($p.Y) by $([Front]::Describe([Front]::GetAncestor([Front]::WindowFromPoint($p), 2))), in front is $([Front]::Describe($hwnd))"; continue }
    $was = New-Object Front+POINT; [void][Front]::GetCursorPos([ref]$was)
    [void][Front]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 80; [Front]::mouse_event(2, 0, 0, 0, $none)
    foreach ($i in 1..40) { [void][Front]::SetCursorPos($p.X + $n[2] * $i / 40, $p.Y + $n[3] * $i / 40); [Front]::mouse_event(1, 0, 0, 0, $none); Start-Sleep -Milliseconds 25 }
    Start-Sleep -Milliseconds 500
    if ($env:SHOT_FILE) { $r = New-Object Front+RECT; [void][Front]::GetWindowRect([Front]::GetForegroundWindow(), [ref]$r); $b = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); [Drawing.Graphics]::FromImage($b).CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $b.Save($env:SHOT_FILE) }
    [Front]::mouse_event(4, 0, 0, 0, $none); [void][Front]::SetCursorPos($was.X, $was.Y); 'sent'; continue
  }
  $hwnd = [Front]::GetForegroundWindow(); $r = New-Object Front+RECT; [void][Front]::GetWindowRect($hwnd, [ref]$r)
  $p = New-Object Front+POINT; $p.X = ($r.L + $r.R) / 2; $p.Y = ($r.T + $r.B) / 2
  if ([Front]::GetAncestor([Front]::WindowFromPoint($p), 2) -ne $hwnd) { "covered at $($p.X),$($p.Y) by $([Front]::Describe([Front]::GetAncestor([Front]::WindowFromPoint($p), 2))), in front is $([Front]::Describe($hwnd))"; continue }
  $was = New-Object Front+POINT; [void][Front]::GetCursorPos([ref]$was)
  [void][Front]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 80
  [Front]::keybd_event(17, 0, 0, $none); [Front]::mouse_event(2, 0, 0, 0, $none); [Front]::mouse_event(4, 0, 0, 0, $none); Start-Sleep -Milliseconds 150; [Front]::keybd_event(17, 0, 2, $none)
  [void][Front]::SetCursorPos($was.X, $was.Y); 'sent'
}
