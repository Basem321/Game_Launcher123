using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using RadialLauncher.Infrastructure.Storage;
using Xunit;

namespace RadialLauncher.Tests;

public class AtomicFileTests
{
    [Fact]
    public async Task ConcurrentWritesLeaveOneCompleteFileAndNoTemporaryFiles()
    {
        string directory = Path.Combine(Path.GetTempPath(), $"RadialLauncher.AtomicFile.{Guid.NewGuid():N}");
        Directory.CreateDirectory(directory);
        string path = Path.Combine(directory, "library.json");
        string[] payloads = Enumerable.Range(0, 8)
            .Select(index => new string((char)('a' + index), 32_000))
            .ToArray();

        try
        {
            await Task.WhenAll(payloads.Select(payload => Task.Run(() => AtomicFile.WriteAllText(path, payload))));

            string result = File.ReadAllText(path);
            Assert.Contains(result, payloads);
            Assert.Empty(Directory.GetFiles(directory, "*.tmp"));
        }
        finally
        {
            Directory.Delete(directory, recursive: true);
        }
    }
}
