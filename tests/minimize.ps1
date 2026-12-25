# Minimizes (7) or shows (4) the test copy's window without giving it the keyboard.
param([int]$ProcessId, [int]$How)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class Min {
  public delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern bool ShowWindow(IntPtr h, int how);
  public static void Go(uint id, int how) { EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(40); GetClassNameW(h, s, 40); if (p == id && s.ToString() == "BrowserWindow") { ShowWindow(h, how); return false; } return true; }, IntPtr.Zero); }
}
"@
[Min]::Go($ProcessId, $How)
