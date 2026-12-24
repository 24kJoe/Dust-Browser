# Sends real keys to the browser under test, and only if its window is really in front.
param([int]$ProcessId, [string]$Keys)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Front {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  public static uint Owner() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
}
'@
if ([Front]::Owner() -ne $ProcessId) {
  $window = (Get-Process -Id $ProcessId).MainWindowHandle
  [void][Front]::ShowWindow($window, 6); [void][Front]::ShowWindow($window, 9); [void][Front]::SetForegroundWindow($window)
}
Start-Sleep -Milliseconds 400
foreach ($key in $Keys -split ' ') {
  if ([Front]::Owner() -ne $ProcessId) { 'not in front'; exit 3 }
  [Windows.Forms.SendKeys]::SendWait($key); Start-Sleep -Milliseconds 350
}
'sent'
