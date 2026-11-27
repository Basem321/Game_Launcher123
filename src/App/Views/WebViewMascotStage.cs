using System;
using System.Collections.Generic;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher;

internal sealed class WebViewMascotStage : IMascotStage
{
    private readonly MascotSpikeOverlay _overlay;
    private readonly object _gate = new();
    private readonly Dictionary<int, TaskCompletionSource<bool>> _pending = new();
    private int _requestId;
    private bool _prepared;
    private bool _failed;
    private bool _disposed;
    private Rect _robotBounds;
    private bool _canPoke;

    public event EventHandler Impact;
    internal bool IsReady => _prepared && !_failed && !_disposed && _overlay.IsReady;
    internal bool HasFailed => _failed;

    internal WebViewMascotStage(MascotSpikeOverlay overlay)
    {
        _overlay = overlay ?? throw new ArgumentNullException(nameof(overlay));
        _overlay.MessageReceived += OnMessageReceived;
    }

    internal async Task PrepareAsync(
        double width,
        double height,
        double dpr,
        double wheelRadius,
        string spinDirection,
        Point wheelCenter,
        Rect buttonBounds,
        CancellationToken cancellationToken = default)
    {
        await _overlay.Ready.WaitAsync(TimeSpan.FromSeconds(20), cancellationToken);
        await SendSetupAsync(width, height, dpr, wheelRadius, spinDirection, wheelCenter, buttonBounds);
        _prepared = true;
    }

    internal Task SendSetupAsync(
        double width,
        double height,
        double dpr,
        double wheelRadius,
        string spinDirection,
        Point wheelCenter,
        Rect buttonBounds) =>
        _overlay.PostMessageAsync(new
        {
            type = "mascot.setup",
            viewport = new { w = width, h = height, dpr },
            wheel = new { cx = wheelCenter.X, cy = wheelCenter.Y, r = wheelRadius },
            button = new
            {
                x = buttonBounds.X,
                y = buttonBounds.Y,
                w = buttonBounds.Width,
                h = buttonBounds.Height
            },
            spinDirection
        });

    public Task EnterAsync(CancellationToken cancellationToken) => PlayAsync("enter", cancellationToken);
    public Task ReachAsync(CancellationToken cancellationToken) => PlayAsync("reach", cancellationToken);
    public Task PushAsync(CancellationToken cancellationToken) => PlayAsync("push", cancellationToken);
    public Task WalkAwayAsync(CancellationToken cancellationToken) => PlayAsync("walkAway", cancellationToken);
    public Task WaitAsync(CancellationToken cancellationToken) => PlayAsync("wait", cancellationToken);
    public Task ReactAsync(CancellationToken cancellationToken) => PlayAsync("react", cancellationToken);
    public Task ExitAsync(CancellationToken cancellationToken) => PlayAsync("exit", cancellationToken);

    public Task AbortAsync(CancellationToken cancellationToken) => SendStepAsync(
        "mascot.abort", "abort", cancellationToken);

    internal bool IsPointOnMascot(Point overlayPoint)
    {
        lock (_gate) return _canPoke && _robotBounds.Contains(overlayPoint);
    }

    internal Task PokeAsync()
    {
        if (!IsReady) return Task.CompletedTask;
        lock (_gate)
        {
            if (!_canPoke) return Task.CompletedTask;
        }
        return _overlay.PostMessageAsync(new { type = "mascot.poke" });
    }

    internal Task InterruptAngryAsync() =>
        IsReady ? _overlay.PostMessageAsync(new { type = "mascot.cancelAngry" }) : Task.CompletedTask;

    private async Task PlayAsync(string step, CancellationToken cancellationToken)
    {
        if (!IsReady) throw new InvalidOperationException("Mascot stage is not ready.");
        await SendStepAsync("mascot.play", step, cancellationToken);
    }

    private async Task SendStepAsync(string type, string step, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        int requestId = Interlocked.Increment(ref _requestId);
        var completion = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        lock (_gate)
        {
            if (_disposed) throw new ObjectDisposedException(nameof(WebViewMascotStage));
            if (_failed) throw new InvalidOperationException("Mascot stage has failed.");
            _pending.Add(requestId, completion);
        }

        try
        {
            await _overlay.PostMessageAsync(new
            {
                type,
                step,
                @params = new { requestId }
            });
            TimeSpan timeout = step == "wait" ? TimeSpan.FromSeconds(30)
                : step == "abort" ? TimeSpan.FromSeconds(2)
                : TimeSpan.FromSeconds(22);
            await completion.Task.WaitAsync(timeout, cancellationToken);
        }
        finally
        {
            lock (_gate) _pending.Remove(requestId);
        }
    }

    private void OnMessageReceived(JsonElement message)
    {
        string type = ReadString(message, "type");
        if (type == "mascot.event")
        {
            string name = ReadString(message, "name");
            if (name == "impact")
            {
                try { Impact?.Invoke(this, EventArgs.Empty); }
                catch { }
            }
            if (!string.IsNullOrEmpty(name)) MascotSoundMap.Play(name);
            return;
        }

        if (type == "mascot.bounds")
        {
            bool canPoke = message.TryGetProperty("canPoke", out JsonElement pokeVal) &&
                           pokeVal.ValueKind == JsonValueKind.True;
            double x = ReadDouble(message, "x");
            double y = ReadDouble(message, "y");
            double w = ReadDouble(message, "w");
            double h = ReadDouble(message, "h");
            lock (_gate)
            {
                _canPoke = canPoke;
                _robotBounds = canPoke && w > 0 && h > 0 ? new Rect(x, y, w, h) : Rect.Empty;
            }
            return;
        }

        if (type == "mascot.error")
        {
            Fail(ReadString(message, "message"));
            return;
        }

        if (type != "mascot.stepDone" ||
            !message.TryGetProperty("requestId", out JsonElement idValue) ||
            !idValue.TryGetInt32(out int requestId)) return;

        TaskCompletionSource<bool> completion;
        lock (_gate) _pending.TryGetValue(requestId, out completion);
        completion?.TrySetResult(true);
    }

    private void Fail(string message)
    {
        _failed = true;
        _prepared = false;
        var error = new InvalidOperationException(string.IsNullOrWhiteSpace(message)
            ? "Mascot stage failed."
            : message);
        TaskCompletionSource<bool>[] pending;
        lock (_gate) pending = new List<TaskCompletionSource<bool>>(_pending.Values).ToArray();
        foreach (TaskCompletionSource<bool> completion in pending) completion.TrySetException(error);
    }

    internal async Task DisposeAsync()
    {
        if (_disposed) return;
        _disposed = true;
        _overlay.MessageReceived -= OnMessageReceived;
        var error = new ObjectDisposedException(nameof(WebViewMascotStage));
        TaskCompletionSource<bool>[] pending;
        lock (_gate) pending = new List<TaskCompletionSource<bool>>(_pending.Values).ToArray();
        foreach (TaskCompletionSource<bool> completion in pending) completion.TrySetException(error);
        await _overlay.ShutdownAsync();
    }

    private static string ReadString(JsonElement root, string name) =>
        root.TryGetProperty(name, out JsonElement value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? ""
            : "";

    private static double ReadDouble(JsonElement root, string name) =>
        root.TryGetProperty(name, out JsonElement value) && value.TryGetDouble(out double number)
            ? number
            : 0;
}
