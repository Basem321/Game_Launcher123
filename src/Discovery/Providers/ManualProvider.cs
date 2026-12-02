using System.Text.Json;

namespace RadialLauncher.Discovery.Providers;

public class ManualProvider : IGameProvider
{
    public string Name => "Manual";

    static string ManualGamesPath => Path.Combine(
        !string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR"))
            ? Environment.GetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR")!.Trim()
            : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher"),
        "games.json");

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            if (!File.Exists(ManualGamesPath))
                return Task.FromResult<IReadOnlyList<DetectedGame>>(games);

            var json = File.ReadAllText(ManualGamesPath);
            var list = JsonSerializer.Deserialize<List<DetectedGame>>(json,
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
            if (list != null)
                games.AddRange(list);
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }
}

