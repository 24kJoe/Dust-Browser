using Browser.Core;

namespace Browser.Core.Tests;

public class HttpsPolicyTests
{
    static readonly Uri Insecure = new("http://a.test/page");
    readonly HttpsPolicy policy = new();

    [Theory]
    [InlineData("https://example.com")]
    [InlineData("http://localhost:3000")]
    [InlineData("http://127.0.0.1")]
    [InlineData("http://[::1]/")]
    public void Allows_secure_and_local_pages(string url) =>
        Assert.Equal(HttpsAction.Allow, policy.Decide(new Uri(url)));

    [Fact]
    public void Upgrades_an_insecure_site_first() =>
        Assert.Equal(HttpsAction.Upgrade, policy.Decide(Insecure));

    [Fact]
    public void Warns_instead_of_looping_when_a_site_redirects_back_to_http()
    {
        policy.Decide(Insecure);
        Assert.Equal(HttpsAction.Warn, policy.Decide(Insecure));
        Assert.Equal(HttpsAction.Warn, policy.Decide(Insecure));
    }

    [Fact]
    public void Warns_after_a_failed_upgrade()
    {
        policy.UpgradeFailed("A.test");
        Assert.Equal(HttpsAction.Warn, policy.Decide(Insecure));
    }

    [Fact]
    public void Continuing_applies_to_that_host_only()
    {
        policy.AllowInsecure("a.test");
        Assert.Equal(HttpsAction.Allow, policy.Decide(Insecure));
        Assert.Equal(HttpsAction.Upgrade, policy.Decide(new Uri("http://b.a.test/")));
    }

    [Fact]
    public void Tries_https_again_after_a_secure_load()
    {
        policy.Decide(Insecure);
        policy.SecureLoadSucceeded("a.test");
        Assert.Equal(HttpsAction.Upgrade, policy.Decide(Insecure));
    }
}
