using System.Text.Json;

namespace RadialLauncher.Discovery.Providers;

public class EpicProvider : IGameProvider
{
    public string Name => "Epic";

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            var manifestsDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData),
                "Epic", "EpicGamesLauncher", "Data", "Manifests");
            if (!Directory.Exists(manifestsDir))
                return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
            foreach (var file in Directory.GetFiles(manifestsDir, "*.item"))
            {
                ct.ThrowIfCancellationRequested();
                try
                {
                    var json = File.ReadAllText(file);
                    using var doc = JsonDocument.Parse(json);
                    var root = doc.RootElement;
                    var name = root.TryGetProperty("DisplayName", out var np) ? np.GetString() : null;
                    var installDir = root.TryGetProperty("InstallLocation", out var ip) ? ip.GetString() : null;
                    var appName = root.TryGetProperty("AppName", out var ap) ? ap.GetString() : null;
                    var exe = root.TryGetProperty("LaunchExecutable", out var ep) ? ep.GetString() : null;
                    if (string.IsNullOrEmpty(name) || string.IsNullOrEmpty(appName)) continue;
                    string exePath = !string.IsNullOrEmpty(installDir) && !string.IsNullOrEmpty(exe)
                        ? Path.Combine(installDir, exe) : "";
                    games.Add(new DetectedGame(
                        Name: name, Source: "Epic",
                        LaunchTarget: $"com.epicgames.launcher://apps/{appName}?action=launch&silent=true",
                        LaunchArgs: "", InstallDir: installDir ?? "", ExePath: exePath,
                        SteamAppId: "", UniqueId: $"Epic_{appName}"));
                }
                catch { }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }
}
