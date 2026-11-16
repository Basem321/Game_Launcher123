#nullable enable
using System;

namespace RadialLauncher.Core.Theming
{
    /// <summary>
    /// Pure algorithm to extract the dominant, most vibrant accent color from an image's raw pixels.
    /// Operates on 64x64 or similar downscaled pixel buffers.
    /// </summary>
    public static class AccentColorExtractor
    {
        public const string DefaultFallbackHex = "#A855F7";
        private const int HueBucketCount = 12; // 30 degrees per bucket

        /// <summary>
        /// Extracts the most saturated, representative accent color from raw pixel bytes.
        /// </summary>
        /// <param name="pixelData">Raw pixel bytes.</param>
        /// <param name="bytesPerPixel">Bytes per pixel: 4 for BGRA/RGBA, 3 for BGR/RGB.</param>
        /// <param name="isBgra">True if blue is at offset 0 (standard Windows BGRA), false if red is at offset 0.</param>
        /// <returns>Hex color string formatted as #RRGGBB.</returns>
        public static string ExtractAccentHex(ReadOnlySpan<byte> pixelData, int bytesPerPixel = 4, bool isBgra = true)
        {
            if (pixelData.IsEmpty || bytesPerPixel < 3)
                return DefaultFallbackHex;

            int totalPixels = pixelData.Length / bytesPerPixel;
            if (totalPixels == 0)
                return DefaultFallbackHex;

            Span<int> bucketCount = stackalloc int[HueBucketCount];
            Span<double> bucketSatSum = stackalloc double[HueBucketCount];
            Span<long> bucketRSum = stackalloc long[HueBucketCount];
            Span<long> bucketGSum = stackalloc long[HueBucketCount];
            Span<long> bucketBSum = stackalloc long[HueBucketCount];

            int rOffset = isBgra ? 2 : 0;
            int gOffset = 1;
            int bOffset = isBgra ? 0 : 2;
            int aOffset = 3;

            int qualifyingPixels = 0;

            for (int i = 0; i < pixelData.Length; i += bytesPerPixel)
            {
                if (bytesPerPixel >= 4 && pixelData[i + aOffset] < 64)
                    continue;

                byte r = pixelData[i + rOffset];
                byte g = pixelData[i + gOffset];
                byte b = pixelData[i + bOffset];

                double rNorm = r / 255.0;
                double gNorm = g / 255.0;
                double bNorm = b / 255.0;

                double max = Math.Max(rNorm, Math.Max(gNorm, bNorm));
                double min = Math.Min(rNorm, Math.Min(gNorm, bNorm));
                double delta = max - min;

                // Brightness / Value check: ignore < 15% (0.15) or > 90% (0.90)
                if (max < 0.15 || max > 0.90)
                    continue;

                // Ignore near-grayscale pixels (saturation < 0.15)
                double saturation = max > 0.0 ? delta / max : 0.0;
                if (saturation < 0.15)
                    continue;

                // Calculate Hue in degrees [0, 360)
                double hue = 0.0;
                if (delta > 0.00001)
                {
                    if (Math.Abs(max - rNorm) < 0.00001)
                    {
                        hue = 60.0 * (((gNorm - bNorm) / delta) % 6.0);
                    }
                    else if (Math.Abs(max - gNorm) < 0.00001)
                    {
                        hue = 60.0 * (((bNorm - rNorm) / delta) + 2.0);
                    }
                    else
                    {
                        hue = 60.0 * (((rNorm - gNorm) / delta) + 4.0);
                    }

                    if (hue < 0.0) hue += 360.0;
                }

                int bucketIdx = (int)(hue / (360.0 / HueBucketCount));
                if (bucketIdx < 0) bucketIdx = 0;
                if (bucketIdx >= HueBucketCount) bucketIdx = HueBucketCount - 1;

                bucketCount[bucketIdx]++;
                bucketSatSum[bucketIdx] += saturation;
                bucketRSum[bucketIdx] += r;
                bucketGSum[bucketIdx] += g;
                bucketBSum[bucketIdx] += b;
                qualifyingPixels++;
            }

            if (qualifyingPixels == 0)
                return DefaultFallbackHex;

            int bestBucket = -1;
            double bestScore = -1.0;

            for (int b = 0; b < HueBucketCount; b++)
            {
                int count = bucketCount[b];
                if (count == 0) continue;

                double avgSat = bucketSatSum[b] / count;
                // Score balances frequency and vibrancy: count * (avgSat^1.5)
                double score = count * Math.Pow(avgSat, 1.5);

                if (score > bestScore)
                {
                    bestScore = score;
                    bestBucket = b;
                }
            }

            if (bestBucket < 0 || bucketCount[bestBucket] == 0)
                return DefaultFallbackHex;

            int countBest = bucketCount[bestBucket];
            byte avgR = (byte)Math.Clamp(bucketRSum[bestBucket] / countBest, 0, 255);
            byte avgG = (byte)Math.Clamp(bucketGSum[bestBucket] / countBest, 0, 255);
            byte avgB = (byte)Math.Clamp(bucketBSum[bestBucket] / countBest, 0, 255);

            return $"#{avgR:X2}{avgG:X2}{avgB:X2}";
        }
    }
}
