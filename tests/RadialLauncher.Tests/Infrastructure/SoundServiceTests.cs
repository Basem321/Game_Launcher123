#nullable enable
using System;
using System.Reflection;
using System.Threading;
using Xunit;
using RadialLauncher;

namespace RadialLauncher.Tests.Infrastructure;

public class SoundServiceTests
{
    [Fact]
    public void SoundService_PacksAndKeys_AreProperlyLoaded()
    {
        var type = typeof(SoundService);
        var packLoadedField = type.GetField("_packLoaded", BindingFlags.NonPublic | BindingFlags.Static)!;
        var hoverKeyField = type.GetField("HoverKey", BindingFlags.NonPublic | BindingFlags.Static)!;
        var clickKeyField = type.GetField("ClickKey", BindingFlags.NonPublic | BindingFlags.Static)!;

        bool packLoaded = (bool)packLoadedField.GetValue(null)!;
        string hoverKey = (string)hoverKeyField.GetValue(null)!;
        string clickKey = (string)clickKeyField.GetValue(null)!;

        Assert.True(packLoaded, "Sound pack must be loaded from embedded resources");
        Assert.False(string.IsNullOrWhiteSpace(hoverKey), "Hover key must be resolved");
        Assert.False(string.IsNullOrWhiteSpace(clickKey), "Click key must be resolved");
    }

    [Fact]
    public void SoundService_HoverAndClick_ExecuteWithoutExceptions()
    {
        SoundService.Hover();
        SoundService.Click();
    }

    [Fact]
    public void SoundService_Throttle_SuppressesRapidTicks()
    {
        var type = typeof(SoundService);
        var lastHoverTickField = type.GetField("_lastHoverTick", BindingFlags.NonPublic | BindingFlags.Static)!;
        long previous = (long)lastHoverTickField.GetValue(null)!;
        long tick = Environment.TickCount64;

        try
        {
            // Seed the throttle timestamp so audio loading/device setup cannot affect the timing.
            lastHoverTickField.SetValue(null, tick);
            SoundService.Hover();
            long after = (long)lastHoverTickField.GetValue(null)!;

            Assert.Equal(tick, after);
        }
        finally
        {
            lastHoverTickField.SetValue(null, previous);
        }
    }

    [Fact]
    public void SoundService_FullscreenMuting_MutesHover()
    {
        SoundService.SetVideoFullscreen(true);
        var type = typeof(SoundService);
        var lastHoverTickField = type.GetField("_lastHoverTick", BindingFlags.NonPublic | BindingFlags.Static)!;
        long tickBefore = (long)lastHoverTickField.GetValue(null)!;

        SoundService.Hover();
        long tickAfter = (long)lastHoverTickField.GetValue(null)!;

        Assert.Equal(tickBefore, tickAfter);

        // Reset
        SoundService.SetVideoFullscreen(false);
    }
}
