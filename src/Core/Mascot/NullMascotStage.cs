using System;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher.Core.Mascot;

/// <summary>No-op choreography that starts the wheel at the push impact point.</summary>
public sealed class NullMascotStage : IMascotStage
{
    public event EventHandler Impact;

    public Task EnterAsync(CancellationToken cancellationToken) => Task.CompletedTask;
    public Task ReachAsync(CancellationToken cancellationToken) => Task.CompletedTask;

    public Task PushAsync(CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        Impact?.Invoke(this, EventArgs.Empty);
        return Task.CompletedTask;
    }

    public Task WalkAwayAsync(CancellationToken cancellationToken) => Task.CompletedTask;

    public Task WaitAsync(CancellationToken cancellationToken) =>
        Task.Delay(Timeout.InfiniteTimeSpan, cancellationToken);

    public Task ReactAsync(CancellationToken cancellationToken) => Task.CompletedTask;
    public Task ExitAsync(CancellationToken cancellationToken) => Task.CompletedTask;
    public Task AbortAsync(CancellationToken cancellationToken) => Task.CompletedTask;
}
