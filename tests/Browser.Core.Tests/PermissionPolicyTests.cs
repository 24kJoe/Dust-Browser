using Browser.Core;

namespace Browser.Core.Tests;

public class PermissionPolicyTests
{
    [Theory]
    [InlineData("Camera")]
    [InlineData("Microphone")]
    [InlineData("Geolocation")]
    [InlineData("Notifications")]
    [InlineData("ClipboardRead")]
    public void Asks_on_secure_or_local_pages_and_denies_on_insecure_ones(string kind)
    {
        Assert.Equal(PermissionAction.Ask, PermissionPolicy.Decide(kind, new Uri("https://example.com")));
        Assert.Equal(PermissionAction.Ask, PermissionPolicy.Decide(kind, new Uri("http://localhost:3000")));
        Assert.Equal(PermissionAction.Deny, PermissionPolicy.Decide(kind, new Uri("http://example.com")));
    }

    [Fact]
    public void Denies_kinds_it_does_not_know() =>
        Assert.Equal(PermissionAction.Deny, PermissionPolicy.Decide("SomethingNew", new Uri("https://example.com")));
}
