# Stands in for a hand that drags a test window by its tab: puts one window's tab at a point of another window, or lets go.
param([int]$ProcessId, [string]$What, [int]$X, [int]$Y)
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Carry {
  public struct POINT { public int X, Y; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  public static string Do(uint wanted, string what, int x, int y) {
    SetProcessDPIAware();
    var found = new List<IntPtr>(); // the one on top first
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(99); GetClassName(h, s, 99); if (p == wanted && s.ToString() == "BrowserWindow") found.Add(h); return true; }, IntPtr.Zero);
    if (found.Count != 2) return found.Count + " windows";
    if (what == "drop") { PostMessage(found[0], 0x232, IntPtr.Zero, IntPtr.Zero); return "done"; }
    var at = new POINT { X = x, Y = y }; ClientToScreen(found[1], ref at);
    SetWindowPos(found[0], IntPtr.Zero, at.X - 60, at.Y - 20, 0, 0, 0x15);
    return "done";
  }
}
'@
[Carry]::Do($ProcessId, $What, $X, $Y)
