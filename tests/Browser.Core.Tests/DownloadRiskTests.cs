using Browser.Core;

namespace Browser.Core.Tests;

public class DownloadRiskTests
{
    [Theory]
    [InlineData("a.exe")]
    [InlineData("invoice.pdf.exe")]
    [InlineData("a.MSI")]
    [InlineData("a.ps1")]
    [InlineData("a.js")]
    [InlineData("a.lnk")]
    [InlineData("a.iso")]
    [InlineData("a.exe. ")]
    public void Flags_files_that_can_run_code(string name) => Assert.True(DownloadRisk.IsRisky(name));

    [Theory]
    [InlineData("a.pdf")]
    [InlineData("a.jpg")]
    [InlineData("a.zip")]
    [InlineData("exe")]
    public void Leaves_ordinary_files_alone(string name) => Assert.False(DownloadRisk.IsRisky(name));
}
