#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

public sealed class MediaLookupTrace
{
    private readonly object _lock = new();
    private readonly Dictionary<string, string> _sources = new(StringComparer.OrdinalIgnoreCase);

    public string OriginalName { get; init; } = "";
    public IReadOnlyList<NameCandidate> Candidates { get; init; } = Array.Empty<NameCandidate>();
    public string FinalImageSource { get; private set; } = "";
    public string FinalVideoSource { get; private set; } = "none";

    public void SetSource(string source, string result)
    {
        lock (_lock) _sources[source] = result;
        MediaLookupDiagnostics.WriteLog(OriginalName, source, result);
    }

    public string GetSource(string source)
    {
        lock (_lock) return _sources.TryGetValue(source, out string? value) ? value : "not queried";
    }

    public void SetFinal(string imageSource, string videoSource)
    {
        FinalImageSource = string.IsNullOrWhiteSpace(imageSource) ? "none" : imageSource;
        FinalVideoSource = string.IsNullOrWhiteSpace(videoSource) ? "none" : videoSource;
        MediaLookupDiagnostics.WriteLog(OriginalName, "Final", $"image={FinalImageSource}; video={FinalVideoSource}");
    }
}

public static class MediaLookupDiagnostics
{
    private static readonly ConcurrentDictionary<string, MediaLookupTrace> Traces = new(StringComparer.OrdinalIgnoreCase);
    private static readonly string LogPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "RadialLauncher", "logs", "media_lookup.log");

    public static MediaLookupTrace Begin(string name, IReadOnlyList<NameCandidate> candidates)
    {
        var trace = new MediaLookupTrace { OriginalName = name, Candidates = candidates };
        Traces[NameNormalizer.Normalize(name)] = trace;
        return trace;
    }

    public static MediaLookupTrace? Get(string name) => Traces.TryGetValue(NameNormalizer.Normalize(name), out var trace) ? trace : null;

    public static void WriteLog(string name, string source, string result)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(LogPath)!);
            string safe = result.Replace('\r', ' ').Replace('\n', ' ');
            File.AppendAllText(LogPath, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss}\t{name}\t{source}\t{safe}{Environment.NewLine}", Encoding.UTF8);
        }
        catch { }
    }
}
