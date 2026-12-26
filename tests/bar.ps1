param([int]$P)
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class W { public delegate bool E(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] public static extern bool EnumWindows(E e, IntPtr l);
 [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, E e, IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); public struct R { public int L,T,Ri,B; }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
 public static string C(IntPtr h){var s=new StringBuilder(200);GetClassName(h,s,200);return s.ToString();}
 public static List<IntPtr> Tops(){var l=new List<IntPtr>();EnumWindows((h,x)=>{l.Add(h);return true;},IntPtr.Zero);return l;}
 public static List<IntPtr> Kids(IntPtr p){var l=new List<IntPtr>();EnumChildWindows(p,(h,x)=>{l.Add(h);return true;},IntPtr.Zero);return l;}
 public static uint O(IntPtr h){uint p;GetWindowThreadProcessId(h,out p);return p;} }
'@
$w = [W]::Tops() | ? { [W]::C($_) -eq 'BrowserWindow' -and [W]::O($_) -eq $P } | select -First 1
$r = New-Object W+R; [void][W]::GetWindowRect($w, [ref]$r); $x = $r.L + 600; $y = $r.T + 12; "window $w $x $y"
$l = [IntPtr](([int64]($y -band 0xffff) -shl 16) -bor ($x -band 0xffff))
$menus = { ([W]::Tops() | ? { [W]::C($_) -eq '#32768' -and [W]::IsWindowVisible($_) }).Count }
foreach ($k in [W]::Kids($w)) { $o = [IntPtr]::Zero; $kr = New-Object W+R; [void][W]::GetWindowRect($k, [ref]$kr)
  if ($kr.T -gt $y -or $kr.B -lt $y) { continue }
  [void][W]::SendMessageTimeout($k, 0x84, [IntPtr]::Zero, $l, 2, 1000, [ref]$o); "$([W]::C($k)) pid $([W]::O($k)) visible $([W]::IsWindowVisible($k)) hit $o" 
  if ([int64]$o -eq 2) { $before = & $menus; [void][W]::PostMessage($k, 0xA4, [IntPtr]2, $l); Start-Sleep -Milliseconds 60; [void][W]::PostMessage($k, 0xA5, [IntPtr]2, $l); Start-Sleep -Milliseconds 700; "windows menus $before -> $(& $menus)" } }
