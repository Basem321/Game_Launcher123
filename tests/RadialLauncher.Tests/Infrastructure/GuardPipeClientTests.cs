using System.Reflection;
using System.Text.Json;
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

    [Fact]
    public void GameStartedPayloadContainsExeHintAndNoClientPid()
    {
        var method = typeof(GuardPipeClient).GetMethod(
            "CreateGameStartedPayload",
            BindingFlags.NonPublic | BindingFlags.Static)!;
        var payload = (byte[])method.Invoke(null, new object[] { "fixture.exe", "balanced" })!;
        using var document = JsonDocument.Parse(payload);
        var root = document.RootElement;

        Assert.Equal(1, root.GetProperty("v").GetInt32());
        Assert.Equal("GameStarted", root.GetProperty("type").GetString());
        Assert.Equal("fixture.exe", root.GetProperty("exe_hint").GetString());
        Assert.Equal("balanced", root.GetProperty("profile").GetString());
        Assert.False(root.TryGetProperty("pid", out _));
        Assert.Equal(
            new[] { "exe_hint", "profile", "type", "v" },
            root.EnumerateObject().Select(property => property.Name).OrderBy(name => name).ToArray());
    }

    [Fact]
    public void GameGuardSettingDefaultsToOff()
    {
        Assert.False(new global::RadialLauncher.AppSettings().GameGuardEnabled);
    }

    [Fact]
    public void MissingAgentPipeIsSwallowedByBestEffortSender()
    {
        var method = typeof(GuardPipeClient).GetMethod(
            "SendBestEffort",
            BindingFlags.NonPublic | BindingFlags.Static,
            binder: null,
            types: new[] { typeof(byte[]), typeof(string) },
            modifiers: null)!;
        string missingPipeName = $"RadialGuardAgent.Test.{Guid.NewGuid():N}";

        var exception = Record.Exception(() =>
            method.Invoke(null, new object[] { Array.Empty<byte>(), missingPipeName }));

        Assert.Null(exception);
    }
}
