const RISKY: &[&str] = &[
    "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "msp", "com", "scr", "pif", "cpl",
    "dll", "sys", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "jar", "reg", "lnk",
    "url", "website", "inf", "chm", "msc", "application", "gadget", "scf", "library-ms", "settingcontent-ms",
    "iso", "img", "vhd", "vhdx", "docm", "xlsm", "pptm", "dotm", "xltm", "xll", "py", "pyw",
    "appref-ms", "diagcab", "msu", "rdp", "ws", "wsc", "sct", "vb", "xlam", "ppam",
];

/// True when opening the file could run code. Only the last extension counts, as in Windows.
pub fn is_risky(file_name: &str) -> bool {
    file_name
        .trim_end_matches([' ', '.'])
        .rsplit_once('.')
        .is_some_and(|(_, ext)| RISKY.contains(&ext.to_ascii_lowercase().as_str()))
}
