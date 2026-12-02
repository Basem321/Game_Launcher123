#nullable enable
using System;
using System.IO;
using System.Linq;
using System.Text.Json;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Naming;
using RadialLauncher.Core.Parsing;
using RadialLauncher.Discovery;
using Xunit;

namespace RadialLauncher.Tests.Core;

public sealed class P5FixtureParityTests
{
    [Fact]
    public void AcfFixture_MatchesCSharpVdfParser()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("acf.json")));
        foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            var appState = VdfParser.GetSection(VdfParser.Parse(item.GetProperty("acf").GetString()!), "AppState");
            Assert.NotNull(appState);
            var expected = item.GetProperty("expected");
            foreach (string field in new[] { "appid", "name", "installdir", "stateFlags" })
            {
                string? wanted = expected.GetProperty(field).ValueKind == JsonValueKind.Null ? null : expected.GetProperty(field).GetString();
                Assert.Equal(wanted, VdfParser.GetString(appState, field));
            }
        }
    }

    [Fact]
    public void NameCandidateFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("name_candidates.json")));
        foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            var actual = NameCandidateGenerator.Generate(item.GetProperty("input").GetString(), item.GetProperty("max").GetInt32());
            var expected = JsonSerializer.Deserialize<NameCandidate[]>(item.GetProperty("expected").GetRawText())!;
            Assert.Equal(expected, actual.ToArray());
        }
    }

    [Fact]
    public void TitleSanityFixture_MatchesCSharp()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("title_sanity.json")));
        foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            string? input = item.GetProperty("input").ValueKind == JsonValueKind.Null ? null : item.GetProperty("input").GetString();
            Assert.Equal(item.GetProperty("expected").GetBoolean(), TitleSanity.IsSaneName(input));
        }
    }

    [Fact]
    public void AppId480Fixture_MatchesCSharpIdentityGate()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("appid_480.json")));
        foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            string? name = item.GetProperty("name").ValueKind == JsonValueKind.Null ? null : item.GetProperty("name").GetString();
            string? appId = item.GetProperty("appId").ValueKind == JsonValueKind.Null ? null : item.GetProperty("appId").GetString();
            Assert.Equal(item.GetProperty("placeholder").GetBoolean(), GameIdentityGate.IsPlaceholderTitle(name, appId));
        }
    }

    [Fact]
    public void EmulatorDetectionFixture_MatchesCSharpResolver()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(FixturePath("emulator_detection.json")));
        foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
        {
            string file = item.GetProperty("file").GetString()!;
            string content = item.GetProperty("content").GetString()!;
            int? actual = SteamIdResolver.ReadEmulatorAppId(file, content);
            int? expected = item.GetProperty("appId").ValueKind == JsonValueKind.Null ? null : int.Parse(item.GetProperty("appId").GetString()!);
            Assert.Equal(item.GetProperty("detected").GetBoolean(), SteamIdResolver.IsEmulatorConfigFileName(file));
            Assert.Equal(expected, actual);
            Assert.Equal(item.GetProperty("trusted").GetBoolean(), actual is > 0 && !SteamIdResolver.IsUntrustedAppId(actual.Value.ToString()));
        }
    }

    [Fact]
    public void WriteP5ExpectedFixtures_WhenOptedIn()
    {
        if (!string.Equals(Environment.GetEnvironmentVariable("RADIAL_WRITE_P5_FIXTURES"), "1", StringComparison.Ordinal)) return;
        Rewrite("name_candidates.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                string input = item.GetProperty("input").GetString()!;
                int max = item.GetProperty("max").GetInt32();
                return new { input, max, expected = NameCandidateGenerator.Generate(input, max) };
            })
        });
        Rewrite("title_sanity.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                string? input = item.GetProperty("input").ValueKind == JsonValueKind.Null ? null : item.GetProperty("input").GetString();
                return new { input, expected = TitleSanity.IsSaneName(input) };
            })
        });
        Rewrite("appid_480.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                string? name = item.GetProperty("name").ValueKind == JsonValueKind.Null ? null : item.GetProperty("name").GetString();
                string? appId = item.GetProperty("appId").ValueKind == JsonValueKind.Null ? null : item.GetProperty("appId").GetString();
                return new { name, appId, placeholder = GameIdentityGate.IsPlaceholderTitle(name, appId) };
            })
        });
        Rewrite("emulator_detection.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                string file = item.GetProperty("file").GetString()!;
                string content = item.GetProperty("content").GetString()!;
                int? id = SteamIdResolver.ReadEmulatorAppId(file, content);
                return new { file, content, detected = SteamIdResolver.IsEmulatorConfigFileName(file), appId = id?.ToString(), trusted = id is > 0 && !SteamIdResolver.IsUntrustedAppId(id.Value.ToString()) };
            })
        });
        Rewrite("acf.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                string acf = item.GetProperty("acf").GetString()!;
                var state = VdfParser.GetSection(VdfParser.Parse(acf), "AppState");
                return new { name = item.GetProperty("name").GetString(), acf, expected = new { appid = VdfParser.GetString(state, "appid"), name = VdfParser.GetString(state, "name"), installdir = VdfParser.GetString(state, "installdir"), stateFlags = VdfParser.GetString(state, "StateFlags") } };
            })
        });
        Rewrite("dedup.json", root => new
        {
            cases = root.GetProperty("cases").EnumerateArray().Select(item =>
            {
                var groups = item.GetProperty("groups").EnumerateArray().Select(group => JsonSerializer.Deserialize<DetectedGame[]>(group.GetRawText()) ?? Array.Empty<DetectedGame>()).ToArray();
                return new { name = item.GetProperty("name").GetString(), groups, expectedUniqueIds = GameDiscoveryService.MergeAndDedup(groups).Select(game => game.UniqueId) };
            })
        });
    }

    private static void Rewrite<T>(string name, Func<JsonElement, T> make)
    {
        string path = FixturePath(name);
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        File.WriteAllText(path, JsonSerializer.Serialize(make(doc.RootElement), new JsonSerializerOptions { WriteIndented = true }) + Environment.NewLine);
    }

    private static string FixturePath(string name)
    {
        string dir = AppContext.BaseDirectory;
        for (int index = 0; index < 8; index++)
        {
            string path = Path.Combine(dir, "tests", "fixtures", name);
            if (File.Exists(path)) return path;
            dir = Directory.GetParent(dir)!.FullName;
        }
        throw new FileNotFoundException($"Fixture not found: {name}");
    }
}
