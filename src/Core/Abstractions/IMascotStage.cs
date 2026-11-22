using System;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Performs one mascot choreography step without depending on a UI framework.</summary>
public interface IMascotStage
{
    event EventHandler Impact;

    Task EnterAsync(CancellationToken cancellationToken);
    Task ReachAsync(CancellationToken cancellationToken);
    Task PushAsync(CancellationToken cancellationToken);
    Task WalkAwayAsync(CancellationToken cancellationToken);
    Task WaitAsync(CancellationToken cancellationToken);
    Task ReactAsync(CancellationToken cancellationToken);
    Task ExitAsync(CancellationToken cancellationToken);
    Task AbortAsync(CancellationToken cancellationToken);
}
