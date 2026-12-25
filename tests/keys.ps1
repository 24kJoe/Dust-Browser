# Sends real keys to the browser under test, and only while its window is really in front.
# Reads one request per line: "keys <SendKeys text>", "click" (Ctrl+click in the middle), "minimize", "raise" or "front".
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
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint how);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static uint Owner() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  public static string Class() { var s = new StringBuilder(200); GetClassName(GetForegroundWindow(), s, 200); return s.ToString(); }
}
'@
[void][Front]::SetProcessDPIAware()
$none = [UIntPtr]::Zero
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $what, $text = $line -split ' ', 2
  if ($what -eq 'front') { "$([Front]::Class())"; continue }
  if ($what -eq 'minimize') { [void][Front]::ShowWindow((Get-Process -Id $ProcessId).MainWindowHandle, 6); Start-Sleep -Milliseconds 500; 'sent'; continue }
  if ($what -eq 'raise') {
    $window = (Get-Process -Id $ProcessId).MainWindowHandle
    if ([Front]::Owner() -ne $ProcessId) { [void][Front]::ShowWindow($window, 6); [void][Front]::ShowWindow($window, 9); [void][Front]::SetForegroundWindow($window); Start-Sleep -Milliseconds 500 }
    if ([Front]::Owner() -eq $ProcessId) { 'sent' } else { 'not in front' }; continue
  }
  if ([Front]::Owner() -ne $ProcessId) { 'not in front'; continue }
  if ($what -eq 'keys') { [Windows.Forms.SendKeys]::SendWait($text); 'sent'; continue }
  $hwnd = [Front]::GetForegroundWindow(); $r = New-Object Front+RECT; [void][Front]::GetWindowRect($hwnd, [ref]$r)
  $p = New-Object Front+POINT; $p.X = ($r.L + $r.R) / 2; $p.Y = ($r.T + $r.B) / 2
  if ([Front]::GetAncestor([Front]::WindowFromPoint($p), 2) -ne $hwnd) { 'not in front'; continue }
  $was = New-Object Front+POINT; [void][Front]::GetCursorPos([ref]$was)
  [void][Front]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 80
  [Front]::keybd_event(17, 0, 0, $none); [Front]::mouse_event(2, 0, 0, 0, $none); [Front]::mouse_event(4, 0, 0, 0, $none); Start-Sleep -Milliseconds 150; [Front]::keybd_event(17, 0, 2, $none)
  [void][Front]::SetCursorPos($was.X, $was.Y); 'sent'
}
