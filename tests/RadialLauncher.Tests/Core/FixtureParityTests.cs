#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Mascot;
using RadialLauncher.Core.Naming;
using RadialLauncher.Core.Parsing;
using RadialLauncher.Core.Wheel;
using RadialLauncher.Discovery;
using RadialLauncher.Infrastructure.Storage;
using Xunit;

namespace RadialLauncher.Tests.Core;

public class FixtureParityTests
{
    private static string FixturePath(string fileName)
    {
        string dir = AppContext.BaseDirectory;
        for (int i = 0; i < 8; i++)
        {
            string candidate = Path.Combine(dir, "tests", "fixtures", fileName);
            if (File.Exists(candidate)) return candidate;
            dir = Directory.GetParent(dir)!.FullName;
        }
        throw new FileNotFoundException($"Fixture not found: {fileName}");
    }

    [Fact]
    public void NamingFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("naming.json")));
        var root = doc.RootElement;

        foreach (var item in root.GetProperty("clean").EnumerateArray())
        {
            string input = item.GetProperty("input").GetString()!;
            string expected = item.GetProperty("expected").GetString()!;
            Assert.Equal(expected, NameCleaner.Clean(input), ignoreCase: true);
        }
        foreach (var item in root.GetProperty("genericExe").EnumerateArray())
        {
            string exe = item.GetProperty("exe").GetString()!;
            bool expected = item.GetProperty("expected").GetBoolean();
            Assert.Equal(expected, NameCleaner.IsGenericExeName(exe));
        }
        foreach (var item in root.GetProperty("normalize").EnumerateArray())
        {
            string input = item.GetProperty("input").GetString()!;
            string expected = item.GetProperty("expected").GetString()!;
            Assert.Equal(expected, NameNormalizer.Normalize(input));
        }
        foreach (var item in root.GetProperty("sameGame").EnumerateArray())
        {
            string a = item.GetProperty("a").GetString()!;
            string b = item.GetProperty("b").GetString()!;
            bool expected = item.GetProperty("expected").GetBoolean();
            Assert.Equal(expected, NameNormalizer.AreSameGame(a, b));
        }
        foreach (var item in root.GetProperty("placeholder").EnumerateArray())
        {
            string? name = item.GetProperty("name").GetString();
            string? appId = item.GetProperty("appId").GetString();
            bool expected = item.GetProperty("expected").GetBoolean();
            Assert.Equal(expected, GameIdentityGate.IsPlaceholderTitle(name, appId));
        }
        foreach (var item in root.GetProperty("cleanDisplay").EnumerateArray())
        {
            Assert.Equal(item.GetProperty("expected").GetString(),
                NameNormalizer.CleanDisplay(item.GetProperty("input").GetString()!));
        }
        foreach (var item in root.GetProperty("similarity").EnumerateArray())
        {
            Assert.Equal(item.GetProperty("expected").GetDouble(),
                NameCleaner.LevenshteinSimilarity(item.GetProperty("source").GetString()!,
                    item.GetProperty("target").GetString()!), 6);
        }
        foreach (var item in root.GetProperty("dropNotAGame").EnumerateArray())
        {
            Assert.Equal(item.GetProperty("expected").GetBoolean(), GameIdentityGate.ShouldDropAsNotAGame(
                item.GetProperty("isManual").GetBoolean(),
                item.GetProperty("hasManualOverride").GetBoolean(),
                item.GetProperty("steamNotFound").GetBoolean(),
                item.GetProperty("igdbNotFound").GetBoolean()));
        }
    }

    [Fact]
    public void ParsingFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("parsing.json")));
        foreach (var c in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            var dict = VdfParser.Parse(c.GetProperty("vdf").GetString()!);
            var path = c.GetProperty("path").EnumerateArray().Select(x => x.GetString()!).ToArray();
            Dictionary<string, object>? cur = dict;
            for (int i = 0; i < path.Length - 1; i++)
            {
                cur = VdfParser.GetSection(cur, path[i]);
                Assert.NotNull(cur);
            }
            Assert.Equal(c.GetProperty("expected").GetString(), VdfParser.GetString(cur, path[^1]));
        }
    }

    [Fact]
    public void DedupFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("dedup.json")));
        foreach (var c in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            var groups = new List<DetectedGame[]>();
            foreach (var g in c.GetProperty("groups").EnumerateArray())
            {
                var list = JsonSerializer.Deserialize<List<DetectedGame>>(g.GetRawText())!;
                groups.Add(list.ToArray());
            }
            var deduped = GameDiscoveryService.MergeAndDedup(groups.ToArray());
            var expected = c.GetProperty("expectedUniqueIds").EnumerateArray().Select(x => x.GetString()!).ToArray();
            Assert.Equal(expected, deduped.Select(x => x.UniqueId).ToArray());
        }
    }

    [Fact]
    public void WheelFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("wheel.json")));
        var root = doc.RootElement;
        foreach (var s in root.GetProperty("sliceCenterAngles").EnumerateArray())
        {
            Assert.Equal(s.GetProperty("expected").GetDouble(),
                WheelGeometry.SliceCenterAngle(s.GetProperty("index").GetInt32(), s.GetProperty("count").GetInt32()), 5);
        }
        foreach (var f in root.GetProperty("fanSpans").EnumerateArray())
        {
            Assert.Equal(f.GetProperty("expected").GetDouble(),
                WheelGeometry.FanSpan(f.GetProperty("childCount").GetInt32()), 5);
        }
        foreach (var h in root.GetProperty("hitTests").EnumerateArray())
        {
            int actual = WheelGeometry.HitTest(
                h.GetProperty("px").GetDouble(), h.GetProperty("py").GetDouble(),
                h.GetProperty("cx").GetDouble(), h.GetProperty("cy").GetDouble(),
                h.GetProperty("count").GetInt32(), h.GetProperty("deadZone").GetDouble(),
                h.GetProperty("outerRadius").GetDouble());
            Assert.Equal(h.GetProperty("expected").GetInt32(), actual);
        }
        foreach (var h in root.GetProperty("franchiseHits").EnumerateArray())
        {
            double angle = h.GetProperty("angleDegrees").GetDouble() * Math.PI / 180.0;
            double radius = h.GetProperty("distance").GetDouble();
            double cx = h.GetProperty("cx").GetDouble(), cy = h.GetProperty("cy").GetDouble();
            bool found = WheelGeometry.TryFranchiseHit(cx + radius * Math.Cos(angle), cy + radius * Math.Sin(angle),
                cx, cy, h.GetProperty("count").GetInt32(),
                h.GetProperty("counts").EnumerateArray().Select(x => x.GetInt32()).ToArray(),
                h.GetProperty("outerRadius").GetDouble(), out int parent, out int child);
            int expectedParent = h.GetProperty("expectedParent").GetInt32();
            Assert.Equal(expectedParent >= 0, found);
            Assert.Equal(expectedParent, parent);
            Assert.Equal(h.GetProperty("expectedChild").GetInt32(), child);
        }
        foreach (var spin in root.GetProperty("spinPlans").EnumerateArray())
        {
            var plan = SpinPlanner.PlanSpin(spin.GetProperty("sliceCount").GetInt32(),
                new Random(spin.GetProperty("seed").GetInt32()), spin.GetProperty("durationSeconds").GetDouble());
            Assert.Equal(spin.GetProperty("expectedTarget").GetInt32(), plan.TargetSlice);
            Assert.Equal(spin.GetProperty("expectedSteps").GetInt32(), plan.Steps.Count);
            if (plan.Steps.Count == 0)
            {
                Assert.Equal(0, plan.TotalDurationSeconds);
                continue;
            }
            Assert.Equal(plan.TargetSlice, plan.Steps[^1].SliceIndex);
        }
    }

    [Fact]
    public void ModelsFixture_MatchesCSharpSchemas()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("models.json")));
        var root = doc.RootElement;

        var game = JsonSerializer.Deserialize<DetectedGame>(root.GetProperty("game").GetRawText())!;
        Assert.Equal("Example Game", game.GetMediaLookupName());
        Assert.Equal("FolderScan", game.Source);

        var serializer = new JavaScriptSerializer();
        var item = (Dictionary<string, object>)serializer.DeserializeObject(root.GetProperty("item").GetRawText())!;
        Assert.Contains("Franchise", item.Keys);
        Assert.Contains("MediaLookupName", item.Keys);
        var group = (Dictionary<string, object>)serializer.DeserializeObject(root.GetProperty("group").GetRawText())!;
        Assert.Equal("#FF7A2E", group["Accent"]);
        Assert.Contains("Items", group.Keys);
        AssertSchema(typeof(DetectedGame).GetProperties(BindingFlags.Instance | BindingFlags.Public).Select(p => p.Name), root, "gameSchema");
        AssertSchema(typeof(ItemConfig).GetFields(BindingFlags.Instance | BindingFlags.Public).Select(f => f.Name), root, "itemSchema");
        AssertSchema(typeof(GroupConfig).GetFields(BindingFlags.Instance | BindingFlags.Public).Select(f => f.Name), root, "groupSchema");

        var settings = JsonSerializer.Deserialize<AppSettings>(root.GetProperty("settings").GetRawText())!;
        Assert.False(settings.GameGuardEnabled);
        Assert.True(settings.SoundsEnabled);
        Assert.Equal(0.7, settings.SoundVolume);
        Assert.Equal("", settings.MediaProxyUrl);
        Assert.False(settings.IgdbCredentialsConfigured);
        Assert.False(settings.SteamGridDbKeyConfigured);
        var writtenSettings = JsonSerializer.SerializeToElement(settings, new JsonSerializerOptions
        {
            DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull
        });
        string[] actualSettingKeys = writtenSettings.EnumerateObject().Select(p => p.Name).OrderBy(x => x, StringComparer.Ordinal).ToArray();
        string[] expectedSettingKeys = root.GetProperty("settingsSchema").EnumerateArray()
            .Select(x => x.GetString()!).OrderBy(x => x, StringComparer.Ordinal).ToArray();
        Assert.Equal(expectedSettingKeys, actualSettingKeys);
        foreach (var proxy in root.GetProperty("mediaProxyCases").EnumerateArray())
        {
            var candidate = new AppSettings { MediaProxyUrl = proxy.GetProperty("url").GetString()! };
            Assert.Equal(proxy.GetProperty("expected").GetBoolean(), candidate.HasMediaProxy);
        }
    }

    [Fact]
    public void SpinSequenceFixture_MatchesCSharpStates()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("spin_sequence.json")));
        string[] expected = doc.RootElement.GetProperty("normalSequenceOrder")
            .EnumerateArray().Select(x => x.GetString()!).ToArray();
        string[] actual = Enum.GetNames<SpinSequenceState>()
            .Where(name => name is not "Idle" and not "Aborted").ToArray();
        Assert.Equal(expected, actual);
    }

    private static void AssertSchema(IEnumerable<string> actual, JsonElement root, string schemaName)
    {
        string[] actualNames = actual.OrderBy(x => x, StringComparer.Ordinal).ToArray();
        string[] expectedNames = root.GetProperty(schemaName).EnumerateArray()
            .Select(x => x.GetString()!).OrderBy(x => x, StringComparer.Ordinal).ToArray();
        Assert.Equal(expectedNames, actualNames);
    }
}
