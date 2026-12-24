using Browser.Core;

namespace Browser.Core.Tests;

public sealed class StoresTests : IDisposable
{
    readonly string dir = Directory.CreateTempSubdirectory("browser-tests-").FullName;
    public void Dispose() => Directory.Delete(dir, true);

    static PageEntry Page(string url, string title = "Title") => new(url, title, DateTimeOffset.UnixEpoch);

    [Fact]
    public void History_survives_a_restart_newest_first()
    {
        var store = new HistoryStore(dir);
        store.Add(Page("https://one.test/"));
        store.Add(Page("https://two.test/"));
        Assert.Equal(["https://two.test/", "https://one.test/"], new HistoryStore(dir).Search("").Select(p => p.Url));
    }

    [Fact]
    public void History_search_matches_title_and_address_ignoring_case()
    {
        var store = new HistoryStore(dir);
        store.Add(Page("https://one.test/", "Cat pictures"));
        store.Add(Page("https://CATS.test/", "Other"));
        store.Add(Page("https://three.test/", "Dogs"));
        Assert.Equal(2, store.Search("cat").Count);
    }

    [Fact]
    public void History_removes_one_entry_or_all()
    {
        var store = new HistoryStore(dir);
        store.Add(Page("https://one.test/"));
        store.Add(Page("https://two.test/"));
        store.Remove(Page("https://one.test/"));
        Assert.Equal("https://two.test/", Assert.Single(new HistoryStore(dir).Search("")).Url);
        store.Clear();
        Assert.Empty(new HistoryStore(dir).Search(""));
    }

    [Fact]
    public void History_drops_the_oldest_past_ten_thousand()
    {
        JsonFile.Save(Path.Combine(dir, "history.json"),
            Enumerable.Range(0, 10_000).Select(i => Page($"https://{i}.test/")).ToList());
        var store = new HistoryStore(dir);
        store.Add(Page("https://new.test/"));
        var all = store.Search("");
        Assert.Equal(10_000, all.Count);
        Assert.Equal("https://new.test/", all[0].Url);
        Assert.Equal("https://9998.test/", all[^1].Url);
    }

    [Fact]
    public void Favorites_toggle_on_and_off_and_survive_a_restart()
    {
        new FavoritesStore(dir).Toggle(Page("https://one.test/"));
        var store = new FavoritesStore(dir);
        Assert.True(store.Contains("https://one.test/"));
        store.Toggle(Page("https://one.test/", "Renamed"));
        Assert.Empty(new FavoritesStore(dir).Items);
    }

    [Fact]
    public void Settings_have_defaults_and_survive_a_restart()
    {
        var store = new SettingsStore(dir);
        Assert.Equal("https://duckduckgo.com/?q=", store.SearchPrefix);
        Assert.Equal(ThemeChoice.System, store.Theme);
        Assert.True(store.RestoreTabs);
        store.SearchPrefix = "https://www.google.com/search?q=";
        store.Theme = ThemeChoice.Dark;
        store.RestoreTabs = false;
        var again = new SettingsStore(dir);
        Assert.Equal("https://www.google.com/search?q=", again.SearchPrefix);
        Assert.Equal(ThemeChoice.Dark, again.Theme);
        Assert.False(again.RestoreTabs);
    }

    [Fact]
    public void A_search_address_that_is_not_https_falls_back_to_the_default()
    {
        File.WriteAllText(Path.Combine(dir, "settings.json"), """{"SearchPrefix":"http://evil.test/?q="}""");
        Assert.Equal(SettingsStore.DefaultSearch, new SettingsStore(dir).SearchPrefix);
    }

    [Fact]
    public void Session_survives_a_restart()
    {
        new SessionStore(dir).Save(["https://one.test/", "https://two.test/"], 1);
        var session = new SessionStore(dir).Load();
        Assert.Equal(["https://one.test/", "https://two.test/"], session.Urls);
        Assert.Equal(1, session.Active);
    }

    [Theory]
    [InlineData("{ not json")]
    [InlineData("")]
    [InlineData("null")]
    [InlineData("[null]")]
    public void A_damaged_file_is_set_aside_and_defaults_are_used(string content)
    {
        var path = Path.Combine(dir, "history.json");
        File.WriteAllText(path, content);
        var store = new HistoryStore(dir);
        Assert.Empty(store.Search(""));
        store.Add(Page("https://one.test/"));
        Assert.Single(new HistoryStore(dir).Search(""));
    }

    [Fact]
    public void A_damaged_file_is_kept_as_bad()
    {
        var path = Path.Combine(dir, "settings.json");
        File.WriteAllText(path, "{ not json");
        Assert.Equal(ThemeChoice.System, new SettingsStore(dir).Theme);
        Assert.Equal("{ not json", File.ReadAllText(path + ".bad"));
    }

    [Fact]
    public void Closed_tabs_come_back_latest_first_and_keep_25()
    {
        var closed = new ClosedTabs();
        Assert.Null(closed.Pop());
        for (var i = 0; i < 30; i++) closed.Push($"{i}");
        Assert.Equal("29", closed.Pop());
        var count = 1;
        while (closed.Pop() is not null) count++;
        Assert.Equal(25, count);
    }
}
