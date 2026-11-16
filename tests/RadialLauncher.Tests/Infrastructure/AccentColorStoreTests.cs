#nullable enable
using System;
using System.IO;
using Xunit;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.Tests.Infrastructure
{
    public class AccentColorStoreTests : IDisposable
    {
        private readonly string _tempFile;

        public AccentColorStoreTests()
        {
            _tempFile = Path.Combine(Path.GetTempPath(), $"accent_test_{Guid.NewGuid():N}.json");
        }

        public void Dispose()
        {
            try { if (File.Exists(_tempFile)) File.Delete(_tempFile); } catch { }
        }

        [Fact]
        public void Store_SetsAndRetrievesColor()
        {
            var store = new AccentColorStore(_tempFile);
            Assert.Null(store.TryGet("game_1"));

            store.Set("game_1", "#FF5500");
            Assert.Equal("#FF5500", store.TryGet("game_1"));

            // Check reload from disk
            var reloaded = new AccentColorStore(_tempFile);
            Assert.Equal("#FF5500", reloaded.TryGet("game_1"));
        }

        [Fact]
        public void Store_ExpiredEntry_ReturnsNull()
        {
            var store = new AccentColorStore(_tempFile);
            store.Set("game_old", "#00FF00");

            // Manually overwrite with old timestamp > 30 days
            string json = File.ReadAllText(_tempFile);
            string expiredDate = DateTime.UtcNow.AddDays(-35).ToString("o");
            json = System.Text.RegularExpressions.Regex.Replace(json, @"\d{4}-\d{2}-\d{2}T[^\s""]+", expiredDate);
            File.WriteAllText(_tempFile, json);

            var reloaded = new AccentColorStore(_tempFile);
            Assert.Null(reloaded.TryGet("game_old"));
        }
    }
}
