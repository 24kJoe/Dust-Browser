namespace Browser.Core;

public enum PermissionAction { Ask, Deny }

public static class PermissionPolicy
{
    private static readonly HashSet<string> Askable =
        ["Camera", "Microphone", "Geolocation", "Notifications", "ClipboardRead"];

    public static PermissionAction Decide(string kind, Uri origin) =>
        Askable.Contains(kind) && (origin.Scheme == Uri.UriSchemeHttps || origin.IsLoopback)
            ? PermissionAction.Ask
            : PermissionAction.Deny;
}
