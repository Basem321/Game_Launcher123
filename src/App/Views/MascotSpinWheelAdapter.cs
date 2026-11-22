using System;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher;

/// <summary>Starts the existing wheel animator and reports its stop to the Core sequence.</summary>
internal sealed class MascotSpinWheelAdapter : ISpinWheel
{
    private readonly Func<Task> _startSpin;
    private readonly TaskCompletionSource<bool> _completed =
        new(TaskCreationOptions.RunContinuationsAsynchronously);
    private int _started;

    internal MascotSpinWheelAdapter(Func<Task> startSpin) =>
        _startSpin = startSpin ?? throw new ArgumentNullException(nameof(startSpin));

    public Task Completed => _completed.Task;

    public void StartSpin()
    {
        if (Interlocked.Exchange(ref _started, 1) != 0) return;
        _ = ObserveSpinAsync();
    }

    private async Task ObserveSpinAsync()
    {
        try
        {
            await _startSpin().ConfigureAwait(false);
            _completed.TrySetResult(true);
        }
        catch (OperationCanceledException ex)
        {
            _completed.TrySetCanceled(ex.CancellationToken);
        }
        catch (Exception ex)
        {
            _completed.TrySetException(ex);
        }
    }
}
