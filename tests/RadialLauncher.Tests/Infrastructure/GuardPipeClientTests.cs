using System.Reflection;
using RadialLauncher.Infrastructure.Windows;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public sealed class GuardPipeClientTests
{
    [Fact]
    public void LauncherGuardClientTargetsTheUserAgentPipe()
    {
        var pipeName = typeof(GuardPipeClient)
            .GetField("PipeName", BindingFlags.NonPublic | BindingFlags.Static)
            ?.GetRawConstantValue();

        Assert.Equal("RadialGuardAgent", pipeName);
    }
}
