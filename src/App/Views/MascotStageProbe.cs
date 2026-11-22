using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Mascot;

namespace RadialLauncher;

/// <summary>Hidden integration probe for the WebView2 bridge and repeated scene lifecycle.</summary>
internal static class MascotStageProbe
{
    private static readonly SpinSequenceState[] CancelStates =
    {
        SpinSequenceState.Enter,
        SpinSequenceState.Reach,
        SpinSequenceState.Push,
        SpinSequenceState.WalkAway,
        SpinSequenceState.Wait,
        SpinSequenceState.React,
        SpinSequenceState.Exit
    };

    internal static async Task RunAsync(WebViewMascotStage stage, int sceneCount)
    {
        MascotSpikeOverlay.Record("probe=begin");
        foreach (SpinSequenceState state in CancelStates)
            await VerifyCancellationAsync(stage, state);

        for (int index = 1; index <= sceneCount; index++)
        {
            var watch = Stopwatch.StartNew();
            var wheel = new MascotSpinWheelAdapter(() => Task.Delay(TimeSpan.FromSeconds(2.8)));
            var sequence = new SpinSequence(stage, wheel, () => { });
            await sequence.RunAsync();
            MascotSpikeOverlay.Record($"probe=scene index={index}/{sceneCount} state={sequence.State} elapsedMs={watch.ElapsedMilliseconds}");
        }
        MascotSpikeOverlay.Record("probe=complete");
    }

    private static async Task VerifyCancellationAsync(WebViewMascotStage stage, SpinSequenceState target)
    {
        using var cancellation = new CancellationTokenSource();
        var reached = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        var sequence = new SpinSequence(stage,
            new MascotSpinWheelAdapter(() => target is SpinSequenceState.React or SpinSequenceState.Exit
                ? Task.Delay(TimeSpan.FromSeconds(3), cancellation.Token)
                : Task.Delay(Timeout.InfiniteTimeSpan, cancellation.Token)),
            () => { });
        sequence.StateChanged += (sender, state) =>
        {
            if (state == target) reached.TrySetResult(true);
        };

        Task run = sequence.RunAsync(cancellation.Token);
        await reached.Task.WaitAsync(TimeSpan.FromSeconds(15));
        await Task.Delay(100);
        cancellation.Cancel();
        try
        {
            await run;
            throw new InvalidOperationException($"Cancellation did not interrupt {target}.");
        }
        catch (OperationCanceledException)
        {
            if (sequence.State != SpinSequenceState.Aborted)
                throw new InvalidOperationException($"Cancellation at {target} ended in {sequence.State}.");
        }
        MascotSpikeOverlay.Record($"probe=cancel state={target} result=passed");
    }
}
