# Which of the browser window's views lies in front at a place inside the window: prints its size.
param([int]$ProcessId, [int]$X, [int]$Y)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class Front {
  public delegate bool Each(IntPtr h, IntPtr l);
  public struct Rect { public int Left, Top, Right, Bottom; }
  public struct Place { public int X, Y; }
  [DllImport("user32")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32")] static extern bool ClientToScreen(IntPtr h, ref Place p);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  public static string At(uint id, int x, int y) {
    IntPtr window = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(40); GetClassNameW(h, s, 40); if (p == id && s.ToString() == "BrowserWindow") { window = h; return false; } return true; }, IntPtr.Zero);
    var at = new Place { X = x, Y = y }; ClientToScreen(window, ref at);
    for (var c = GetWindow(window, 5); c != IntPtr.Zero; c = GetWindow(c, 2)) {
      Rect r; GetWindowRect(c, out r);
      if (IsWindowVisible(c) && at.X >= r.Left && at.X < r.Right && at.Y >= r.Top && at.Y < r.Bottom) return (r.Right - r.Left) + "x" + (r.Bottom - r.Top);
    }
    return "none";
  }
}
"@
[void][Front]::SetProcessDPIAware()
[Front]::At($ProcessId, $X, $Y)
