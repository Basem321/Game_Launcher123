using System.IO;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public class MascotSoundMapTests
{
    [Fact]
    public void TauntEvent_IsGatedByEasterEggSetting()
    {
        var map = MascotSoundMap.Load(File.ReadAllText(FindSoundsJson()));

        Assert.Null(map.Resolve("taunt", easterEggEnabled: false, roll: 0.0, nowMs: 1000));
        var enabled = map.Resolve("taunt", easterEggEnabled: true, roll: 0.0, nowMs: 2000);
        Assert.NotNull(enabled);
        Assert.Equal("robot_voice_angry.wav", enabled.Value.File);
    }

    [Fact]
    public void FootstepEvent_AlternatesAndRespectsCooldown()
    {
        var map = MascotSoundMap.Load(File.ReadAllText(FindSoundsJson()));

        var first = map.Resolve("footstep", easterEggEnabled: false, roll: 0.0, nowMs: 100);
        var blocked = map.Resolve("footstep", easterEggEnabled: false, roll: 0.0, nowMs: 120);
        var second = map.Resolve("footstep", easterEggEnabled: false, roll: 0.0, nowMs: 300);

        Assert.NotNull(first);
        Assert.Equal("robot_step_1.wav", first.Value.File);
        Assert.Null(blocked);
        Assert.NotNull(second);
        Assert.Equal("robot_step_2.wav", second.Value.File);
    }

    [Fact]
    public void UnknownEvent_ReturnsNull()
    {
        var map = MascotSoundMap.Load(File.ReadAllText(FindSoundsJson()));
        Assert.Null(map.Resolve("nonexistent", easterEggEnabled: true, roll: 0.0, nowMs: 500));
    }

    private static string FindSoundsJson()
    {
        string dir = Path.GetDirectoryName(typeof(MascotSoundMapTests).Assembly.Location)!;
        for (int i = 0; i < 6; i++)
        {
            string candidate = Path.Combine(dir, "assets", "web", "mascot", "sounds.json");
            if (File.Exists(candidate)) return candidate;
            dir = Path.GetDirectoryName(dir)!;
        }
        throw new FileNotFoundException("Could not find assets/web/mascot/sounds.json");
    }
}
