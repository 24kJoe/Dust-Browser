using System.Net;
using System.Net.Sockets;
using System.Text.RegularExpressions;

namespace Browser.Core;

/// <summary>Turns what was typed in the address bar into a page to open.</summary>
public static partial class AddressParser
{
    [GeneratedRegex(@"^(?<host>\[[0-9a-fA-F:.]+\]|[^\s/?#:@\\\[\]]+)(:\d{1,5})?([/?#]\S*)?$")]
    private static partial Regex AddressShape();

    /// <summary>Only http and https are ever opened; all other text becomes a search.</summary>
    public static Uri Resolve(string text, string searchPrefix)
    {
        text = text.Trim();

        if ((text.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
             text.StartsWith("https://", StringComparison.OrdinalIgnoreCase)) &&
            Uri.TryCreate(text, UriKind.Absolute, out var full))
            return full;

        var match = AddressShape().Match(text);
        if (match.Success && LooksLikeHost(match.Groups["host"].Value) &&
            Uri.TryCreate("https://" + text, UriKind.Absolute, out var guessed))
        {
            return guessed.IsLoopback && Uri.TryCreate("http://" + text, UriKind.Absolute, out var local)
                ? local
                : guessed;
        }

        return new Uri(searchPrefix + Uri.EscapeDataString(text));
    }

    /// <summary>The host the page really comes from, with non-ASCII letters shown as punycode.</summary>
    public static string DisplayHost(Uri uri)
    {
        var host = uri.HostNameType == UriHostNameType.IPv6 ? uri.Host : uri.IdnHost;
        return uri.IsDefaultPort ? host : $"{host}:{uri.Port}";
    }

    private static bool LooksLikeHost(string host)
    {
        if (host.StartsWith('[') || host.Equals("localhost", StringComparison.OrdinalIgnoreCase))
            return true;

        var labels = host.TrimEnd('.').Split('.');
        if (labels.Length < 2 || labels.Any(l => l.Length == 0))
            return false;

        if (IPAddress.TryParse(host, out var ip))
            return ip.AddressFamily == AddressFamily.InterNetwork && labels.Length == 4;

        var last = labels[^1];
        return last.Length >= 2 && char.IsLetter(last[0]);
    }
}
