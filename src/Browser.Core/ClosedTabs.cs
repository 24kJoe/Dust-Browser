namespace Browser.Core;

public class ClosedTabs
{
    private readonly List<string> urls = [];

    public void Push(string url)
    {
        urls.Add(url);
        if (urls.Count > 25) urls.RemoveAt(0);
    }

    public string? Pop()
    {
        if (urls.Count == 0) return null;
        var last = urls[^1];
        urls.RemoveAt(urls.Count - 1);
        return last;
    }
}
