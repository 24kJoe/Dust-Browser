using Browser.Core;

namespace Browser.Core.Tests;

public class AddressParserTests
{
    const string Search = "https://duckduckgo.com/?q=";

    [Theory]
    [InlineData("example.com", "https://example.com/")]
    [InlineData("  example.com/a?b=c ", "https://example.com/a?b=c")]
    [InlineData("example.com:8443/x", "https://example.com:8443/x")]
    [InlineData("localhost:3000", "http://localhost:3000/")]
    [InlineData("127.0.0.1:8080/a", "http://127.0.0.1:8080/a")]
    [InlineData("http://example.com", "http://example.com/")]
    [InlineData("HTTPS://Example.com", "https://example.com/")]
    public void Opens_addresses(string text, string expected) =>
        Assert.Equal(expected, AddressParser.Resolve(text, Search).AbsoluteUri);

    [Theory]
    [InlineData("what is node.js", "what%20is%20node.js")]
    [InlineData("cats", "cats")]
    [InlineData("a&b=c #1", "a%26b%3Dc%20%231")]
    [InlineData("javascript:alert(1)", "javascript%3Aalert%281%29")]
    [InlineData("data:text/html,hi", "data%3Atext%2Fhtml%2Chi")]
    [InlineData("file:///C:/secret.txt", "file%3A%2F%2F%2FC%3A%2Fsecret.txt")]
    [InlineData("3.14", "3.14")]
    [InlineData("me@example.com", "me%40example.com")]
    public void Searches_for_everything_else(string text, string query) =>
        Assert.Equal(Search + query, AddressParser.Resolve(text, Search).AbsoluteUri);

    [Fact]
    public void Shows_the_real_host_when_the_address_carries_a_fake_one() =>
        Assert.Equal("evil.example", AddressParser.DisplayHost(new Uri("https://apple.com@evil.example/")));

    [Fact]
    public void Shows_lookalike_letters_as_punycode() =>
        Assert.StartsWith("xn--", AddressParser.DisplayHost(new Uri("https://\u0430pple.com/")));

    [Fact]
    public void Shows_a_nonstandard_port() =>
        Assert.Equal("example.com:8443", AddressParser.DisplayHost(new Uri("https://example.com:8443/")));
}
