namespace Browser.Core;

public static class DownloadRisk
{
    private static readonly HashSet<string> Risky = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".msi", ".msix", ".msixbundle", ".appx", ".appxbundle", ".appinstaller", ".msp", ".com",
        ".scr", ".pif", ".cpl", ".dll", ".sys", ".bat", ".cmd", ".ps1", ".psm1", ".vbs", ".vbe", ".js",
        ".jse", ".wsf", ".wsh", ".hta", ".jar", ".reg", ".lnk", ".url", ".website", ".inf", ".chm", ".msc",
        ".application", ".gadget", ".scf", ".library-ms", ".settingcontent-ms", ".iso", ".img", ".vhd",
        ".vhdx", ".docm", ".xlsm", ".pptm", ".dotm", ".xltm", ".xll", ".py", ".pyw"
    };

    /// <summary>True when opening the file could run code. Only the last extension counts, as in Windows.</summary>
    public static bool IsRisky(string fileName) =>
        Risky.Contains(Path.GetExtension(fileName.TrimEnd(' ', '.')));
}
