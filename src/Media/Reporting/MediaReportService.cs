#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

public static class MediaReportService
{
    private static readonly string AppDataDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher");

    public static async Task<string> RunForLocalLibraryAsync(CancellationToken ct = default)
    {
        string libraryPath = Path.Combine(AppDataDirectory, "library.json");
        if (!File.Exists(libraryPath))
            throw new FileNotFoundException("The local game library cache does not exist yet.", libraryPath);

        string libraryJson = File.ReadAllText(libraryPath);
        List<DetectedGame> games;
        if (libraryJson.TrimStart().StartsWith("{", StringComparison.Ordinal))
        {
            using var doc = JsonDocument.Parse(libraryJson);
            if (!doc.RootElement.TryGetProperty("games", out var gamesEl) ||
                gamesEl.ValueKind != JsonValueKind.Array)
                throw new InvalidDataException("library.json has an unexpected shape (missing 'games').");
            games = JsonSerializer.Deserialize<List<DetectedGame>>(gamesEl.GetRawText(),
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true }) ?? new List<DetectedGame>();
        }
        else
        {
            games = JsonSerializer.Deserialize<List<DetectedGame>>(libraryJson,
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true }) ?? new List<DetectedGame>();
        }

        var nonSteam = games.Where(game => game != null &&
                !string.Equals(game.Source, "Steam", StringComparison.OrdinalIgnoreCase) &&
                string.IsNullOrWhiteSpace(game.SteamAppId) &&
                !string.IsNullOrWhiteSpace(game.Name))
            .GroupBy(game => NameNormalizer.Normalize(game.GetMediaLookupName()), StringComparer.OrdinalIgnoreCase)
            .Select(group => group.First())
            .ToList();

        var report = new StringBuilder();
        report.AppendLine("# Radial Launcher media lookup report");
        report.AppendLine();
        report.AppendLine($"Generated: {DateTime.Now:yyyy-MM-dd HH:mm:ss}");
        report.AppendLine($"Games without a trusted Steam AppID in the current local library: {nonSteam.Count}");
        report.AppendLine();
        report.AppendLine("| Original name | Search candidates tried | Steam lookup | IGDB | SteamGridDB | Final background | Final video |");
        report.AppendLine("|---|---|---|---|---|---|---|");

        foreach (var game in nonSteam)
        {
            ct.ThrowIfCancellationRequested();
            string originalName = game.GetMediaLookupName();
            GameMediaInfo? media = await SteamMediaService.GetGameMediaAsync(originalName, ct, null, game.ExePath);
            MediaLookupTrace? existingTrace = MediaLookupDiagnostics.Get(originalName);
            MediaLookupTrace trace = existingTrace ??
                                     MediaLookupDiagnostics.Begin(originalName, NameCandidateGenerator.Generate(originalName, 5));
            if (media != null && existingTrace == null)
            {
                trace.SetSource("Steam", media.SteamLookupResult ?? "lookup details unavailable");
                trace.SetSource("IGDB", media.IgdbLookupResult ?? "lookup details unavailable");
                trace.SetSource("SteamGridDB", media.SteamGridDbLookupResult ?? "lookup details unavailable");
                trace.SetFinal(media.ImageSource, media.VideoSource);
            }
            report.AppendLine("| " + Cell(trace.OriginalName) + " | " + CandidateCell(trace.Candidates) + " | " +
                Cell(trace.GetSource("Steam")) + " | " + Cell(trace.GetSource("IGDB")) + " | " +
                Cell(trace.GetSource("SteamGridDB")) + " | " + Cell(trace.FinalImageSource) + " | " +
                Cell(trace.FinalVideoSource) + " |");
        }

        string reportPath = Path.Combine(AppDataDirectory, "logs", "media-report.md");
        Directory.CreateDirectory(Path.GetDirectoryName(reportPath)!);
        File.WriteAllText(reportPath, report.ToString(), Encoding.UTF8);
        Console.WriteLine(report.ToString());
        Console.WriteLine($"Full report: {reportPath}");
        return reportPath;
    }

    private static string CandidateCell(IReadOnlyList<NameCandidate> candidates) =>
        string.Join("<br>", candidates.Select((candidate, index) =>
            $"{index + 1}. {Cell(candidate.Name)}" + (candidate.Reduced ? " (strict 0.95)" : "")));

    private static string Cell(string value) =>
        (value ?? "").Replace("|", "\\|").Replace("\r", "").Replace("\n", " ");
}
