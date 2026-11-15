#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;
using RadialLauncher.Media;
using Xunit;

namespace RadialLauncher.Tests.Media;

public class MediaResolverTests
{
    private sealed class FakeMediaSource : IMediaSource
    {
        public string Name { get; }
        private readonly Func<MediaQuery, MediaResult?> _resolveFunc;
        public int CallCount { get; private set; }

        public FakeMediaSource(string name, Func<MediaQuery, MediaResult?> resolveFunc)
        {
            Name = name;
            _resolveFunc = resolveFunc;
        }

        public Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
        {
            CallCount++;
            return Task.FromResult(_resolveFunc(query));
        }
    }

    [Fact]
    public async Task ResolveAsync_SystemAction_ReturnsSystemResultInstantly()
    {
        var resolver = new MediaResolver(Array.Empty<IMediaSource>());
        var query = new MediaQuery { Title = "Open Location" };

        var result = await resolver.ResolveAsync(query, CancellationToken.None);

        Assert.NotNull(result);
        Assert.Equal("System", result.Genre);
        Assert.Equal("Local", result.Source);
    }

    [Fact]
    public async Task ResolveAsync_EmptyTitle_ReturnsNull()
    {
        var resolver = new MediaResolver(Array.Empty<IMediaSource>());
        var query = new MediaQuery { Title = "" };

        var result = await resolver.ResolveAsync(query, CancellationToken.None);

        Assert.Null(result);
    }

    [Fact]
    public async Task ResolveAsync_GracefullyHandles_SourceThrowingException()
    {
        var faultySource = new FakeMediaSource("Steam", _ => throw new InvalidOperationException("API down"));
        var localSource = new FakeMediaSource("Local", q => new MediaResult
        {
            Title = q.Title,
            Description = "Fallback Description",
            Source = "Local"
        });

        var resolver = new MediaResolver(new IMediaSource[] { faultySource, localSource });
        var query = new MediaQuery { Title = "Test Game Fault Tolerance Unique" };

        var result = await resolver.ResolveAsync(query, CancellationToken.None);

        Assert.NotNull(result);
        Assert.Equal("Test Game Fault Tolerance Unique", result.Title);
    }

    [Fact]
    public async Task ResolveAsync_RespectsOverride_WhenProvided()
    {
        var source = new FakeMediaSource("Steam", q =>
        {
            if (q.SteamAppId == "730")
            {
                return new MediaResult
                {
                    Title = "Counter-Strike 2",
                    AppId = "730",
                    Source = "Steam"
                };
            }
            return null;
        });

        var resolver = new MediaResolver(new IMediaSource[] { source });
        var query = new MediaQuery
        {
            Title = "UnitTestSourceOverrideGame_42",
            Override = new OverrideEntry { AppId = "730", DisplayName = "Counter-Strike 2" }
        };

        var result = await resolver.ResolveAsync(query, CancellationToken.None);

        Assert.NotNull(result);
        Assert.Equal("730", result.AppId);
    }

    [Fact]
    public async Task ResolveAsync_FillsMissingPieces_FromSecondarySource()
    {
        var steamSource = new FakeMediaSource("Steam", q => new MediaResult
        {
            Title = "Partial Steam Game",
            AppId = "12345",
            Source = "Steam",
            Description = "" // missing description
        });

        var proxySource = new FakeMediaSource("Proxy", q => new MediaResult
        {
            Title = "Partial Steam Game",
            Description = "Filled from Proxy",
            Source = "Proxy"
        });

        var resolver = new MediaResolver(new IMediaSource[] { steamSource, proxySource });
        var query = new MediaQuery
        {
            Title = "UniquePartialGame_98765"
        };

        var result = await resolver.ResolveAsync(query, CancellationToken.None);

        Assert.NotNull(result);
        Assert.Equal("12345", result.AppId);
        Assert.Equal("Filled from Proxy", result.Description);
    }
}
