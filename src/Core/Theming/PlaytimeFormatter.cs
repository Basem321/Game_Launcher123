#nullable enable
using System;

namespace RadialLauncher.Core.Theming;

/// <summary>
/// Formats playtime minutes and last played timestamp into human-readable strings.
/// (e.g. "42 h · Last played 3 days ago").
/// </summary>
public static class PlaytimeFormatter
{
    public static string FormatHours(double minutes)
    {
        if (minutes <= 0) return "";
        double h = minutes / 60.0;
        if (h >= 10) return $"{h:0} h";
        if (h >= 1) return $"{h:0.0} h";
        int m = (int)Math.Round(minutes);
        return m > 0 ? $"{m} m" : "< 1 m";
    }

    public static string FormatLastPlayed(DateTime lastPlayedUtc, DateTime? nowUtc = null)
    {
        DateTime now = nowUtc ?? DateTime.UtcNow;
        if (lastPlayedUtc > now) return "Last played just now";

        TimeSpan span = now - lastPlayedUtc;
        if (span.TotalHours < 1) return "Last played just now";
        if (span.TotalHours < 24) return "Last played today";
        if (span.TotalHours < 48) return "Last played yesterday";

        int days = (int)Math.Floor(span.TotalDays);
        if (days < 30) return $"Last played {days} days ago";
        if (days < 365)
        {
            int months = Math.Max(1, days / 30);
            return months == 1 ? "Last played 1 month ago" : $"Last played {months} months ago";
        }
        int years = Math.Max(1, days / 365);
        return years == 1 ? "Last played 1 year ago" : $"Last played {years} years ago";
    }

    public static string? Format(double minutes, DateTime? lastPlayedUtc, DateTime? nowUtc = null)
    {
        string hours = FormatHours(minutes);
        string lastPlayed = lastPlayedUtc.HasValue ? FormatLastPlayed(lastPlayedUtc.Value, nowUtc) : "";

        if (!string.IsNullOrEmpty(hours) && !string.IsNullOrEmpty(lastPlayed))
            return $"{hours} · {lastPlayed}";

        if (!string.IsNullOrEmpty(hours))
            return hours;

        if (!string.IsNullOrEmpty(lastPlayed))
            return lastPlayed;

        return null;
    }
}
