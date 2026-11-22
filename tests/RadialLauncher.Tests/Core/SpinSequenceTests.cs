using System;
using System.Collections.Generic;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Mascot;

namespace RadialLauncher.Tests.Core;

public sealed class SpinSequenceTests
{
    [Fact]
    public async Task RunsInOrderAndRevealsAtWheelCompletionBeforeReact()
    {
        var order = new List<string>();
        var stage = new FakeStage(order) { SignalImpactDuringPush = true };
        var wheel = new FakeWheel(order);
        bool revealed = false;
        var sequence = new SpinSequence(stage, wheel, () => { revealed = true; order.Add("reveal"); });

        Task run = sequence.RunAsync();
        await stage.WaitStarted.Task.WaitAsync(TimeSpan.FromSeconds(2));
        Assert.False(revealed);
        Assert.Equal(1, wheel.StartCount);
        wheel.Stop();
        await run;

        Assert.Equal(new[] { "enter", "reach", "push", "start", "walk", "wait", "reveal", "react", "exit" }, order);
        Assert.Equal(SpinSequenceState.Done, sequence.State);
    }

    [Fact]
    public async Task StartsWheelOnlyOnceWhenStageRaisesImpactMoreThanOnce()
    {
        var stage = new FakeStage(new List<string>()) { SignalImpactDuringPush = true, DuplicateImpact = true };
        var wheel = new FakeWheel(new List<string>(), completeImmediately: true);
        var sequence = new SpinSequence(stage, wheel, () => { });

        await sequence.RunAsync();

        Assert.Equal(1, wheel.StartCount);
    }

    [Theory]
    [InlineData("enter")]
    [InlineData("reach")]
    [InlineData("push")]
    [InlineData("walk")]
    [InlineData("wait")]
    [InlineData("react")]
    [InlineData("exit")]
    public async Task StageFailureNeverSuppressesWheelResult(string failingStep)
    {
        var wheel = new FakeWheel(new List<string>(), completeImmediately: failingStep is not "walk" and not "wait");
        var stage = new FakeStage(new List<string>()) { FailingStep = failingStep };
        if (failingStep == "walk") stage.WalkStarted = wheel.Stop;
        if (failingStep == "wait") stage.WaitBeginning = wheel.Stop;
        bool revealed = false;

        var sequence = new SpinSequence(stage, wheel, () => revealed = true);
        await sequence.RunAsync();

        Assert.Equal(1, wheel.StartCount);
        Assert.True(revealed);
        Assert.Equal(SpinSequenceState.Done, sequence.State);
    }

    [Fact]
    public async Task CompletedWheelCancelsSlowWalkAwayAndMovesToReveal()
    {
        var wheel = new FakeWheel(new List<string>());
        var stage = new FakeStage(new List<string>())
        {
            BlockWalkUntilCancelled = true,
            SignalImpactDuringPush = true,
            WalkStarted = wheel.Stop
        };
        bool revealed = false;

        await new SpinSequence(stage, wheel, () => revealed = true).RunAsync();

        Assert.True(stage.WalkWasCancelled);
        Assert.True(revealed);
        Assert.Equal(1, wheel.StartCount);
    }

    [Theory]
    [InlineData(SpinSequenceState.Enter)]
    [InlineData(SpinSequenceState.Reach)]
    [InlineData(SpinSequenceState.Push)]
    [InlineData(SpinSequenceState.WalkAway)]
    [InlineData(SpinSequenceState.Wait)]
    [InlineData(SpinSequenceState.Reveal)]
    [InlineData(SpinSequenceState.React)]
    [InlineData(SpinSequenceState.Exit)]
    public async Task CancellationAbortsFromEveryActiveState(SpinSequenceState abortAt)
    {
        using var cancellation = new CancellationTokenSource();
        var stage = new FakeStage(new List<string>()) { SignalImpactDuringPush = true };
        var wheel = new FakeWheel(new List<string>());
        var sequence = new SpinSequence(stage, wheel, () => { });
        sequence.StateChanged += (_, state) =>
        {
            if (state == SpinSequenceState.Wait &&
                abortAt is SpinSequenceState.Reveal or SpinSequenceState.React or SpinSequenceState.Exit)
                wheel.Stop();
            if (state == abortAt) cancellation.Cancel();
        };

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => sequence.RunAsync(cancellation.Token));

        Assert.Equal(SpinSequenceState.Aborted, sequence.State);
        Assert.Equal(1, stage.AbortCount);
    }

    [Fact]
    public async Task NullStageStartsSpinAtPushAndCompletesNormally()
    {
        var wheel = new FakeWheel(new List<string>(), completeImmediately: true);
        int revealCount = 0;

        await new SpinSequence(new NullMascotStage(), wheel, () => revealCount++).RunAsync();

        Assert.Equal(1, wheel.StartCount);
        Assert.Equal(1, revealCount);
    }

    [Fact]
    public void LoadsAndValidatesTheShippedCharacterDefinition()
    {
        string path = FindCharacterFile();
        CharacterDefinition definition = CharacterDefinition.Load(File.ReadAllText(path));

        Assert.Equal("RobotExpressive", definition.Name);
        Assert.Equal("character.glb", definition.Model);
        Assert.Equal("Punch", definition.Clips[definition.Steps["push"]]);
        Assert.Equal("Sitting", definition.Clips[definition.Steps["wait"]]);
        Assert.Equal("Wave", definition.Clips[definition.Steps["react"]]);
        Assert.Equal(0.2, definition.Timing.PushImpactSeconds);
        Assert.Equal(0.83, definition.Timing.StepDurationsSeconds["push"]);
        Assert.Equal(0.18, definition.Timing.StepDurationsSeconds["abort"]);
        Assert.Equal(0.48, definition.Tuning.Scale);
        Assert.Equal(90, definition.Tuning.YawDegrees);
        Assert.Equal(-1.0, definition.Tuning.ReferencePosition.X);
        Assert.Equal(0.52, definition.Tuning.ReferencePosition.Y);
    }

    [Theory]
    [InlineData("{}", "name")]
    [InlineData("{\"name\":\"x\",\"model\":\"x.glb\"}", "clips")]
    public void MissingDefinitionFieldsNameTheProblem(string json, string field)
    {
        CharacterDefinitionException error = Assert.Throws<CharacterDefinitionException>(
            () => CharacterDefinition.Load(json));

        Assert.Contains(field, error.Message, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public void InvalidStepDurationNamesTheMissingStage()
    {
        string json = File.ReadAllText(FindCharacterFile()).Replace(
            "\"abort\": 0.18", "\"abort\": 0", StringComparison.Ordinal);

        CharacterDefinitionException error = Assert.Throws<CharacterDefinitionException>(
            () => CharacterDefinition.Load(json));

        Assert.Contains("timing.stepDurationsSeconds.abort", error.Message, StringComparison.Ordinal);
    }

    private static string FindCharacterFile()
    {
        DirectoryInfo directory = new(AppContext.BaseDirectory);
        while (directory != null)
        {
            string candidate = Path.Combine(directory.FullName, "assets", "web", "mascot", "character.json");
            if (File.Exists(candidate)) return candidate;
            directory = directory.Parent;
        }
        throw new FileNotFoundException("Could not locate the shipped character.json from the test directory.");
    }

    private sealed class FakeWheel : ISpinWheel
    {
        private readonly List<string> _order;
        private readonly TaskCompletionSource _completion = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public int StartCount { get; private set; }
        public Task Completed => _completion.Task;

        public FakeWheel(List<string> order, bool completeImmediately = false)
        {
            _order = order;
            if (completeImmediately) _completion.SetResult();
        }

        public void StartSpin()
        {
            StartCount++;
            _order.Add("start");
        }

        public void Stop() => _completion.TrySetResult();
    }

    private sealed class FakeStage : IMascotStage
    {
        private readonly List<string> _order;

        public event EventHandler Impact;
        public readonly TaskCompletionSource WaitStarted = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public string FailingStep { get; init; }
        public bool SignalImpactDuringPush { get; init; }
        public bool DuplicateImpact { get; init; }
        public bool BlockWalkUntilCancelled { get; init; }
        public Action WalkStarted { get; set; }
        public Action WaitBeginning { get; set; }
        public bool WalkWasCancelled { get; private set; }
        public int AbortCount { get; private set; }

        public FakeStage(List<string> order) => _order = order;

        public Task EnterAsync(CancellationToken token) => Step("enter", token);
        public Task ReachAsync(CancellationToken token) => Step("reach", token);

        public Task PushAsync(CancellationToken token)
        {
            _order.Add("push");
            if (SignalImpactDuringPush)
            {
                Impact?.Invoke(this, EventArgs.Empty);
                if (DuplicateImpact) Impact?.Invoke(this, EventArgs.Empty);
            }
            return FailIf("push");
        }

        public async Task WalkAwayAsync(CancellationToken token)
        {
            _order.Add("walk");
            WalkStarted?.Invoke();
            if (BlockWalkUntilCancelled)
            {
                try { await Task.Delay(Timeout.InfiniteTimeSpan, token); }
                catch (OperationCanceledException) { WalkWasCancelled = true; throw; }
            }
            await FailIf("walk");
        }

        public async Task WaitAsync(CancellationToken token)
        {
            _order.Add("wait");
            WaitStarted.TrySetResult();
            WaitBeginning?.Invoke();
            await FailIf("wait");
            await Task.Delay(Timeout.InfiniteTimeSpan, token);
        }

        public Task ReactAsync(CancellationToken token) => Step("react", token);
        public Task ExitAsync(CancellationToken token) => Step("exit", token);
        public Task AbortAsync(CancellationToken token) { AbortCount++; return Task.CompletedTask; }

        private Task Step(string name, CancellationToken token)
        {
            token.ThrowIfCancellationRequested();
            _order.Add(name);
            return FailIf(name);
        }

        private Task FailIf(string name) => FailingStep == name
            ? Task.FromException(new InvalidOperationException("fake stage failure"))
            : Task.CompletedTask;
    }
}
