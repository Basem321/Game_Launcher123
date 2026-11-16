#nullable enable
using System;
using System.Windows.Media;

namespace RadialLauncher.App.Theming;

/// <summary>Calculates and adjusts accent colors, HSV lifts, and artwork average colors.</summary>
public static class ColorHelper
{
    public static Color AverageColor(string imageFile)
    {
        try
        {
            using (System.Drawing.Bitmap bmp = new System.Drawing.Bitmap(imageFile))
            {
                double r = 0, g = 0, b = 0; int n = 0;
                int w = bmp.Width, h = bmp.Height;
                for (int y = 2; y < h - 2; y += 6)
                {
                    for (int x = 2; x < w - 2; x += 6)
                    {
                        System.Drawing.Color c = bmp.GetPixel(x, y);
                        r += c.R; g += c.G; b += c.B; n++;
                    }
                }
                if (n == 0) return Colors.Transparent;
                Color baseC = Color.FromRgb(
                    (byte)Math.Min(255, r / n), (byte)Math.Min(255, g / n), (byte)Math.Min(255, b / n));
                return EnrichAccent(baseC);
            }
        }
        catch { return Colors.Transparent; }
    }

    public static Color EnrichAccent(Color c)
    {
        double r = c.R / 255.0, g = c.G / 255.0, b = c.B / 255.0;
        double max = Math.Max(r, Math.Max(g, b));
        double min = Math.Min(r, Math.Min(g, b));
        if (max <= 0) return c;
        double d = max - min;
        double h, s, v;
        v = max;
        s = max > 0 ? d / max : 0;
        if (d <= 0) h = 0;
        else if (max == r) h = 60 * (((g - b) / d) % 6);
        else if (max == g) h = 60 * ((b - r) / d + 2);
        else h = 60 * ((r - g) / d + 4);
        if (h < 0) h += 360;
        if (s < 0.20) { s = 0.52; }
        if (v < 0.45) { v = 0.55; }
        else if (v > 0.92) { v = 0.85; }
        double C = v * s;
        double hh = h / 60.0;
        double xx = C * (1 - Math.Abs(hh % 2 - 1));
        double rr = 0, gg = 0, bb = 0;
        if (hh < 1) { rr = C; gg = xx; }
        else if (hh < 2) { rr = xx; gg = C; }
        else if (hh < 3) { gg = C; bb = xx; }
        else if (hh < 4) { gg = xx; bb = C; }
        else if (hh < 5) { rr = xx; bb = C; }
        else { rr = C; bb = xx; }
        double mmm = v - C;
        return Color.FromRgb(
            (byte)((rr + mmm) * 255), (byte)((gg + mmm) * 255), (byte)((bb + mmm) * 255));
    }

    public static Color AccentColor(string? hex)
    {
        try
        {
            object? c = ColorConverter.ConvertFromString((hex ?? "").Trim());
            if (c != null) return (Color)c;
        }
        catch { }
        return Color.FromRgb(0xFF, 0x7A, 0x2E);
    }

    /// <summary>
    /// Decodes an image scaled down to 64px width and extracts its dominant vibrant accent color using AccentColorExtractor.
    /// </summary>
    public static string ExtractAccentFromFile(string imagePath)
    {
        try
        {
            if (!System.IO.File.Exists(imagePath))
                return RadialLauncher.Core.Theming.AccentColorExtractor.DefaultFallbackHex;

            var uri = new Uri(imagePath);
            var bmp = new System.Windows.Media.Imaging.BitmapImage();
            bmp.BeginInit();
            bmp.DecodePixelWidth = 64;
            bmp.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
            bmp.UriSource = uri;
            bmp.EndInit();
            bmp.Freeze();

            var converted = new System.Windows.Media.Imaging.FormatConvertedBitmap(bmp, System.Windows.Media.PixelFormats.Bgra32, null, 0);
            converted.Freeze();

            int stride = 64 * 4;
            int h = Math.Max(1, converted.PixelHeight);
            byte[] pixels = new byte[stride * h];
            converted.CopyPixels(pixels, stride, 0);

            return RadialLauncher.Core.Theming.AccentColorExtractor.ExtractAccentHex(pixels, 4, isBgra: true);
        }
        catch
        {
            return RadialLauncher.Core.Theming.AccentColorExtractor.DefaultFallbackHex;
        }
    }
}
