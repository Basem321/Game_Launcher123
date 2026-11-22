using System;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher.Core.Mascot;

public enum SpinSequenceState
{
    Idle,
    Enter,
    Reach,
    Push,
    WalkAway,
    Wait,
    Reveal,
    React,
    Exit,
    Done,
    Aborted
}

/// <summary>Runs mascot steps around an existing spin and reveals as soon as it stops.</summary>
public sealed class SpinSequence
{
    private readonly IMascotStage _mascot;
    private readonly ISpinWheel _wheel;
    private readonly Action _reveal;
    private int _spinStarted;
    private Task _spinCompletion;

    public SpinSequenceState State { get; private set; }
    public event EventHandler<SpinSequenceState> StateChanged;

    public SpinSequence(IMascotStage mascot, ISpinWheel wheel, Action reveal)
    {
        _mascot = mascot ?? throw new ArgumentNullException(nameof(mascot));
        _wheel = wheel ?? throw new ArgumentNullException(nameof(wheel));
        _reveal = reveal ?? throw new ArgumentNullException(nameof(reveal));
    }

    public async Task RunAsync(CancellationToken cancellationToken = default)
    {
        if (State != SpinSequenceState.Idle)
            throw new InvalidOperationException("A spin sequence can only run once.");

        _mascot.Impact += OnImpact;
        try
        {
            await RunPhaseAsync(SpinSequenceState.Enter, _mascot.EnterAsync, cancellationToken).ConfigureAwait(false);
            await RunPhaseAsync(SpinSequenceState.Reach, _mascot.ReachAsync, cancellationToken).ConfigureAwait(false);
            await RunPhaseAsync(SpinSequenceState.Push, _mascot.PushAsync, cancellationToken).ConfigureAwait(false);

            // A failed or incomplete stage must not strand the wheel before its result.
            StartSpinOnce();

            await RunWalkAwayOrFinishAsync(cancellationToken).ConfigureAwait(false);
            await WaitForWheelAsync(cancellationToken).ConfigureAwait(false);

            SetState(SpinSequenceState.Reveal);
            cancellationToken.ThrowIfCancellationRequested();
            try { _reveal(); }
            catch { /* A view callback cannot prevent mascot cleanup. */ }

            await RunPhaseAsync(SpinSequenceState.React, _mascot.ReactAsync, cancellationToken).ConfigureAwait(false);
            await RunPhaseAsync(SpinSequenceState.Exit, _mascot.ExitAsync, cancellationToken).ConfigureAwait(false);
            SetState(SpinSequenceState.Done);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            _mascot.Impact -= OnImpact;
            SetState(SpinSequenceState.Aborted);
            try { await _mascot.AbortAsync(CancellationToken.None).ConfigureAwait(false); }
            catch { /* Aborting visuals must not change the caller's cancellation behavior. */ }
            throw;
        }
        finally
        {
            _mascot.Impact -= OnImpact;
        }
    }

    private async Task RunPhaseAsync(
        SpinSequenceState state,
        Func<CancellationToken, Task> phase,
        CancellationToken cancellationToken)
    {
        SetState(state);
        await IgnoreStageFailureAsync(phase, cancellationToken).ConfigureAwait(false);
    }

    private async Task RunWalkAwayOrFinishAsync(CancellationToken cancellationToken)
    {
        SetState(SpinSequenceState.WalkAway);
        if (SpinIsComplete()) return;

        using var walkCancellation = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        Task walk = IgnoreStageFailureAsync(_mascot.WalkAwayAsync, walkCancellation.Token);
        Task winner = await Task.WhenAny(walk, SpinCompletion).WaitAsync(cancellationToken).ConfigureAwait(false);
        if (winner == SpinCompletion)
        {
            walkCancellation.Cancel();
            await ObserveAsync(walk).ConfigureAwait(false);
        }
        else
        {
            await walk.ConfigureAwait(false);
        }
    }

    private async Task WaitForWheelAsync(CancellationToken cancellationToken)
    {
        if (SpinIsComplete())
        {
            await ObserveSpinCompletionAsync().ConfigureAwait(false);
            return;
        }

        SetState(SpinSequenceState.Wait);
        using var waitCancellation = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        Task wait = IgnoreStageFailureAsync(_mascot.WaitAsync, waitCancellation.Token);
        try
        {
            await SpinCompletion.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            waitCancellation.Cancel();
            await ObserveAsync(wait).ConfigureAwait(false);
            throw;
        }
        catch
        {
            // Wheel completion is the reveal boundary even if its adapter reports a fault.
        }

        waitCancellation.Cancel();
        await ObserveAsync(wait).ConfigureAwait(false);
    }

    private Task SpinCompletion => _spinCompletion ??= _wheel.Completed ?? Task.CompletedTask;

    private bool SpinIsComplete() =>
        Volatile.Read(ref _spinStarted) != 0 && SpinCompletion.IsCompleted;

    private void OnImpact(object sender, EventArgs args) => StartSpinOnce();

    private void StartSpinOnce()
    {
        if (Interlocked.Exchange(ref _spinStarted, 1) != 0) return;
        try
        {
            _wheel.StartSpin();
            _spinCompletion = _wheel.Completed ?? Task.CompletedTask;
        }
        catch
        {
            _spinCompletion = Task.CompletedTask;
        }
    }

    private void SetState(SpinSequenceState state)
    {
        State = state;
        try { StateChanged?.Invoke(this, state); }
        catch { /* Observers cannot break the spin sequence. */ }
    }

    private static async Task IgnoreStageFailureAsync(
        Func<CancellationToken, Task> action,
        CancellationToken cancellationToken)
    {
        try
        {
            cancellationToken.ThrowIfCancellationRequested();
            await action(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch
        {
            // Mascot errors are non-fatal; the spin and result still have to complete.
        }
    }

    private static async Task ObserveAsync(Task task)
    {
        try { await task.ConfigureAwait(false); }
        catch { }
    }

    private async Task ObserveSpinCompletionAsync()
    {
        try { await SpinCompletion.ConfigureAwait(false); }
        catch { }
    }
}
