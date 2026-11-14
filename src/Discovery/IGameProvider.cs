using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher.Discovery;

public interface IGameProvider
{
    string Name { get; }
    Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct);
}
