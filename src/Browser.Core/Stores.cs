namespace Browser.Core;

public record PageEntry(string Url, string Title, DateTimeOffset At);

public enum ThemeChoice { System, Light, Dark }

public record Session(List<string> Urls, int Active)
{
    public Session() : this([], 0) { }
}

public class HistoryStore(string dir)
{
    private const int Limit = 10_000;
    private readonly string path = Path.Combine(dir, "history.json");
    private readonly List<PageEntry> items = Pages.Load(Path.Combine(dir, "history.json"));

    public void Add(PageEntry entry)
    {
        items.Insert(0, entry);
        if (items.Count > Limit) items.RemoveRange(Limit, items.Count - Limit);
        JsonFile.Save(path, items);
    }

    public IReadOnlyList<PageEntry> Search(string text) => Pages.Search(items, text);

    public void Remove(PageEntry entry)
    {
        if (items.Remove(entry)) JsonFile.Save(path, items);
    }

    public void Clear()
    {
        items.Clear();
        JsonFile.Save(path, items);
    }
}

public class FavoritesStore(string dir)
{
    private readonly string path = Path.Combine(dir, "favorites.json");
    private readonly List<PageEntry> items = Pages.Load(Path.Combine(dir, "favorites.json"));

    public IReadOnlyList<PageEntry> Items => items;

    public IReadOnlyList<PageEntry> Search(string text) => Pages.Search(items, text);

    public bool Contains(string url) => items.Any(p => p.Url == url);

    public void Toggle(PageEntry entry)
    {
        if (items.RemoveAll(p => p.Url == entry.Url) == 0) items.Add(entry);
        JsonFile.Save(path, items);
    }
}

public class SettingsStore(string dir)
{
    public const string DefaultSearch = "https://duckduckgo.com/?q=";

    private class Data
    {
        public string? SearchPrefix { get; set; } = DefaultSearch;
        public ThemeChoice Theme { get; set; }
        public bool RestoreTabs { get; set; } = true;
    }

    private readonly string path = Path.Combine(dir, "settings.json");
    private readonly Data data = JsonFile.Load<Data>(Path.Combine(dir, "settings.json"));

    public string SearchPrefix
    {
        get => data.SearchPrefix is { } p && p.StartsWith("https://", StringComparison.Ordinal) &&
               Uri.TryCreate(p, UriKind.Absolute, out _) ? p : DefaultSearch;
        set { data.SearchPrefix = value; JsonFile.Save(path, data); }
    }

    public ThemeChoice Theme
    {
        get => data.Theme;
        set { data.Theme = value; JsonFile.Save(path, data); }
    }

    public bool RestoreTabs
    {
        get => data.RestoreTabs;
        set { data.RestoreTabs = value; JsonFile.Save(path, data); }
    }
}

public class SessionStore(string dir)
{
    private readonly string path = Path.Combine(dir, "session.json");

    public void Save(IReadOnlyList<string> urls, int active) =>
        JsonFile.Save(path, new Session([.. urls], active));

    public Session Load()
    {
        var saved = JsonFile.Load<Session>(path);
        var urls = (saved.Urls ?? []).Where(u => u is not null).ToList();
        return new Session(urls, Math.Clamp(saved.Active, 0, Math.Max(0, urls.Count - 1)));
    }
}

internal static class Pages
{
    public static List<PageEntry> Load(string path) =>
        [.. JsonFile.Load<List<PageEntry?>>(path).OfType<PageEntry>()
            .Where(p => p.Url is not null && p.Title is not null)];

    public static IReadOnlyList<PageEntry> Search(IEnumerable<PageEntry> items, string text) =>
        [.. items.Where(p => p.Title.Contains(text, StringComparison.OrdinalIgnoreCase) ||
                             p.Url.Contains(text, StringComparison.OrdinalIgnoreCase))];
}
