#nullable enable
using System;
using Xunit;
using RadialLauncher.Core.Theming;

namespace RadialLauncher.Tests.Core
{
    public class AccentColorExtractorTests
    {
        [Fact]
        public void ExtractAccentHex_PureRedImage_ReturnsRedAccent()
        {
            // 64x64 pixels, 4 bytes per pixel (BGRA)
            byte[] pixels = new byte[64 * 64 * 4];
            for (int i = 0; i < pixels.Length; i += 4)
            {
                pixels[i + 0] = 20;  // B
                pixels[i + 1] = 20;  // G
                pixels[i + 2] = 200; // R (Brightness ~ 0.78, High saturation)
                pixels[i + 3] = 255; // A
            }

            string hex = AccentColorExtractor.ExtractAccentHex(pixels, 4, isBgra: true);
            Assert.StartsWith("#", hex);
            Assert.Equal("#C81414", hex);
        }

        [Fact]
        public void ExtractAccentHex_PureBlueImage_ReturnsBlueAccent()
        {
            byte[] pixels = new byte[64 * 64 * 4];
            for (int i = 0; i < pixels.Length; i += 4)
            {
                pixels[i + 0] = 210; // B (Brightness ~ 0.82)
                pixels[i + 1] = 40;  // G
                pixels[i + 2] = 30;  // R
                pixels[i + 3] = 255; // A
            }

            string hex = AccentColorExtractor.ExtractAccentHex(pixels, 4, isBgra: true);
            Assert.Equal("#1E28D2", hex);
        }

        [Fact]
        public void ExtractAccentHex_PureGrayImage_ReturnsDefaultFallback()
        {
            // Neutral gray: saturation < 0.15
            byte[] pixels = new byte[64 * 64 * 4];
            for (int i = 0; i < pixels.Length; i += 4)
            {
                pixels[i + 0] = 120; // B
                pixels[i + 1] = 120; // G
                pixels[i + 2] = 120; // R
                pixels[i + 3] = 255; // A
            }

            string hex = AccentColorExtractor.ExtractAccentHex(pixels, 4, isBgra: true);
            Assert.Equal(AccentColorExtractor.DefaultFallbackHex, hex);
        }

        [Fact]
        public void ExtractAccentHex_PureBlackImage_ReturnsDefaultFallback()
        {
            // Pitch black: brightness < 0.15
            byte[] pixels = new byte[64 * 64 * 4];
            for (int i = 0; i < pixels.Length; i += 4)
            {
                pixels[i + 0] = 0;
                pixels[i + 1] = 0;
                pixels[i + 2] = 0;
                pixels[i + 3] = 255;
            }

            string hex = AccentColorExtractor.ExtractAccentHex(pixels, 4, isBgra: true);
            Assert.Equal(AccentColorExtractor.DefaultFallbackHex, hex);
        }

        [Fact]
        public void ExtractAccentHex_EmptyBuffer_ReturnsDefaultFallback()
        {
            string hex = AccentColorExtractor.ExtractAccentHex(ReadOnlySpan<byte>.Empty);
            Assert.Equal(AccentColorExtractor.DefaultFallbackHex, hex);
        }
    }
}
