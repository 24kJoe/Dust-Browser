namespace Browser.Core;

public enum HttpsAction { Allow, Upgrade, Warn }

/// <summary>HTTPS first. One instance per window; nothing is written to disk.</summary>
public class HttpsPolicy
{
    private readonly HashSet<string> upgraded = new(StringComparer.OrdinalIgnoreCase);
    private readonly HashSet<string> allowed = new(StringComparer.OrdinalIgnoreCase);

    public HttpsAction Decide(Uri uri)
    {
        if (uri.Scheme != Uri.UriSchemeHttp || uri.IsLoopback || allowed.Contains(uri.Host))
            return HttpsAction.Allow;

        // Seeing the same host on http again means its https address sent us back.
        return upgraded.Add(uri.Host) ? HttpsAction.Upgrade : HttpsAction.Warn;
    }

    public void UpgradeFailed(string host) => upgraded.Add(host);

    public void AllowInsecure(string host) => allowed.Add(host);

    public void SecureLoadSucceeded(string host) => upgraded.Remove(host);
}
