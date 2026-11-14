#nullable enable
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

public sealed class ArtworkSelection
{
    public string LocalPath { get; init; } = "";
    public string Source { get; init; } = "";
    public bool Panoramic { get; init; }
    public string DominantColor { get; init; } = "#191624";
    public int Width { get; init; }
    public int Height { get; init; }
    public double AspectDistance { get; init; }
}

public sealed class ArtworkCandidatesResult
{
    public ArtworkSelection? Preferred { get; init; }
    public ArtworkSelection? Fallback { get; init; }
    public ArtworkSelection? Panoramic { get; init; }
    public IReadOnlyList<string> Rejections { get; init; } = Array.Empty<string>();
}

public static class BackgroundArtworkService
{
    private const double TargetAspect = 16.0 / 9.0;
    private const double CloseAspectDelta = 0.22;
    private const int PreferredWidth = 1600;
    private const int MinimumWidth = 1280;

    public static async Task<ArtworkCandidatesResult> EvaluateAsync(
        IEnumerable<GameMediaImageCandidate> candidates, string cacheKey, CancellationToken ct)
    {
        ArtworkSelection? preferred = null;
        ArtworkSelection? fallback = null;
        ArtworkSelection? panoramic = null;
        var rejections = new List<string>();

        foreach (var candidate in candidates.Take(12))
        {
            ct.ThrowIfCancellationRequested();
            if (string.IsNullOrWhiteSpace(candidate.Url)) continue;

            string? localPath = await MaterializeAsync(candidate.Url, cacheKey, candidate.Source ?? "unknown", ct);
            if (string.IsNullOrWhiteSpace(localPath))
            {
                rejections.Add($"{candidate.Source}: download failed");
                continue;
            }

            if (!TryGetDimensions(localPath, out int width, out int height))
            {
                rejections.Add($"{candidate.Source}: invalid image");
                continue;
            }

            if (width < MinimumWidth)
            {
                rejections.Add($"{candidate.Source}: {width}px wide (minimum {MinimumWidth}px)");
                continue;
            }

            double ratio = height == 0 ? 0 : (double)width / height;
            double distance = Math.Abs(ratio - TargetAspect);
            var selection = new ArtworkSelection
            {
                LocalPath = localPath,
                Source = candidate.Source ?? "unknown",
                Panoramic = candidate.IsPanoramicFallback || distance > CloseAspectDelta,
                Width = width,
                Height = height,
                AspectDistance = distance,
                DominantColor = ToHex(GetDominantColor(localPath))
            };

            if (candidate.IsPanoramicFallback)
            {
                if (IsBetter(selection, panoramic)) panoramic = selection;
                continue;
            }

            if (width >= PreferredWidth && distance <= CloseAspectDelta)
            {
                preferred = selection;
                break;
            }

            if (IsBetter(selection, fallback)) fallback = selection;
        }

        return new ArtworkCandidatesResult
        {
            Preferred = preferred,
            Fallback = fallback,
            Panoramic = panoramic,
            Rejections = rejections
        };
    }

    public static string CreateLocalFallback(string title, string? iconOrExePath, string cacheKey, out string dominantColor)
    {
        Directory.CreateDirectory(SteamMediaService.ImagesDir);
        string output = Path.Combine(SteamMediaService.ImagesDir, $"fallback_{Hash(cacheKey)}.png");
        if (File.Exists(output))
        {
            dominantColor = ToHex(GetDominantColor(output));
            return output;
        }

        using Bitmap? icon = TryLoadIcon(iconOrExePath);
        Color dominant = icon == null ? Color.FromArgb(104, 73, 151) : GetDominantColor(icon);
        Color dark = Color.FromArgb((int)(dominant.R * 0.19), (int)(dominant.G * 0.19), (int)(dominant.B * 0.19));

        using var canvas = new Bitmap(1920, 1080, PixelFormat.Format32bppArgb);
        using (Graphics graphics = Graphics.FromImage(canvas))
        {
            graphics.SmoothingMode = SmoothingMode.HighQuality;
            graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
            graphics.PixelOffsetMode = PixelOffsetMode.HighQuality;
            using var background = new LinearGradientBrush(
                new Rectangle(0, 0, canvas.Width, canvas.Height), dark, dominant, 28f);
            graphics.FillRectangle(background, 0, 0, canvas.Width, canvas.Height);

            using var vignette = new PathGradientBrush(new[]
            {
                new Point(0, 0), new Point(canvas.Width, 0),
                new Point(canvas.Width, canvas.Height), new Point(0, canvas.Height)
            })
            {
                CenterColor = Color.FromArgb(25, 0, 0, 0),
                SurroundColors = new[]
                {
                    Color.FromArgb(155, 0, 0, 0), Color.FromArgb(155, 0, 0, 0),
                    Color.FromArgb(180, 0, 0, 0), Color.FromArgb(180, 0, 0, 0)
                }
            };
            graphics.FillRectangle(vignette, 0, 0, canvas.Width, canvas.Height);

            if (icon != null)
            {
                int size = 680;
                var bounds = new Rectangle((canvas.Width - size) / 2, 100, size, size);
                using var shadow = new SolidBrush(Color.FromArgb(85, 0, 0, 0));
                graphics.FillEllipse(shadow, bounds.X + 30, bounds.Y + 40, size - 60, size - 60);
                var fit = Fit(icon.Width, icon.Height, new Rectangle(bounds.X + 38, bounds.Y + 38, size - 76, size - 76));
                graphics.DrawImage(icon, fit);
            }

            string displayName = NameCandidateGenerator.Generate(title, 1).FirstOrDefault()?.Name ?? title;
            using var font = new Font("Georgia", 48, FontStyle.Bold, GraphicsUnit.Pixel);
            using var textBrush = new SolidBrush(Color.FromArgb(245, 255, 247, 228));
            using var format = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter };
            graphics.DrawString(displayName, font, textBrush, new RectangleF(100, 820, 1720, 130), format);
        }

        canvas.Save(output, ImageFormat.Png);
        dominantColor = ToHex(dominant);
        return output;
    }

    private static async Task<string?> MaterializeAsync(string url, string cacheKey, string source, CancellationToken ct)
    {
        if (File.Exists(url)) return url;
        string extension = ".jpg";
        try
        {
            string remoteExtension = Path.GetExtension(new Uri(url).AbsolutePath);
            if (remoteExtension.Length is > 0 and <= 5) extension = remoteExtension;
        }
        catch { }
        string fileName = $"art_{Hash(cacheKey + "|" + source + "|" + url)}{extension}";
        return await SteamMediaService.DownloadAndCacheImageAsync(url, fileName, ct);
    }

    private static bool TryGetDimensions(string path, out int width, out int height)
    {
        try
        {
            using var image = Image.FromFile(path, false);
            width = image.Width;
            height = image.Height;
            return width > 0 && height > 0;
        }
        catch
        {
            width = height = 0;
            return false;
        }
    }

    private static bool IsBetter(ArtworkSelection value, ArtworkSelection? current)
    {
        if (current == null) return true;
        bool valueLarge = value.Width >= PreferredWidth;
        bool currentLarge = current.Width >= PreferredWidth;
        if (valueLarge != currentLarge) return valueLarge;
        if (Math.Abs(value.AspectDistance - current.AspectDistance) > 0.001)
            return value.AspectDistance < current.AspectDistance;
        return value.Width > current.Width;
    }

    private static Bitmap? TryLoadIcon(string? path)
    {
        if (string.IsNullOrWhiteSpace(path) || !File.Exists(path)) return null;
        try
        {
            string extension = Path.GetExtension(path);
            if (extension.Equals(".exe", StringComparison.OrdinalIgnoreCase) ||
                extension.Equals(".dll", StringComparison.OrdinalIgnoreCase) ||
                extension.Equals(".lnk", StringComparison.OrdinalIgnoreCase))
            {
                using Icon? icon = Icon.ExtractAssociatedIcon(path);
                return icon?.ToBitmap();
            }
            using var source = Image.FromFile(path);
            return new Bitmap(source);
        }
        catch { return null; }
    }

    private static Color GetDominantColor(string path)
    {
        try
        {
            using var bitmap = new Bitmap(path);
            return GetDominantColor(bitmap);
        }
        catch { return Color.FromArgb(25, 22, 36); }
    }

    private static Color GetDominantColor(Bitmap bitmap)
    {
        long red = 0, green = 0, blue = 0, count = 0;
        int stepX = Math.Max(1, bitmap.Width / 32);
        int stepY = Math.Max(1, bitmap.Height / 32);
        for (int y = 0; y < bitmap.Height; y += stepY)
        for (int x = 0; x < bitmap.Width; x += stepX)
        {
            Color pixel = bitmap.GetPixel(x, y);
            if (pixel.A < 48) continue;
            red += pixel.R; green += pixel.G; blue += pixel.B; count++;
        }
        if (count == 0) return Color.FromArgb(104, 73, 151);
        return Color.FromArgb((int)(red / count), (int)(green / count), (int)(blue / count));
    }

    private static Rectangle Fit(int width, int height, Rectangle bounds)
    {
        double scale = Math.Min((double)bounds.Width / width, (double)bounds.Height / height);
        int drawWidth = Math.Max(1, (int)(width * scale));
        int drawHeight = Math.Max(1, (int)(height * scale));
        return new Rectangle(bounds.X + (bounds.Width - drawWidth) / 2,
            bounds.Y + (bounds.Height - drawHeight) / 2, drawWidth, drawHeight);
    }

    private static string Hash(string value) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(value))).Substring(0, 20).ToLowerInvariant();
    private static string ToHex(Color color) => $"#{color.R:X2}{color.G:X2}{color.B:X2}";
}
