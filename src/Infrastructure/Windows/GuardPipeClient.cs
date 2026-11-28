#nullable enable
using System;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;

namespace RadialLauncher.Infrastructure.Windows;

/// <summary>
/// Fire-and-forget IPC client for the per-user RadialGuard agent pipe.
/// Uses the same 4-byte LE length-prefixed JSON framing as the Rust crates/ipc.
/// Never blocks the UI thread; errors are silently swallowed (Guard is optional).
/// </summary>
public static class GuardPipeClient
{
    private const string PipeName = "RadialGuardAgent";
    private const int ConnectTimeoutMs = 500;
    private const int MaxFrameBytes = 64 * 1024;

    /// <summary>Notifies Guard that a game was launched.</summary>
    public static void NotifyGameStarted(uint pid, string exeName, string profile = "balanced")
    {
        var payload = new
        {
            v = 1,
            type = "GameStarted",
            pid,
            exe = exeName,
            profile
        };
        _ = Task.Run(() => SendBestEffort(payload));
    }

    /// <summary>Notifies Guard that the tracked game stopped.</summary>
    public static void NotifyGameStopped(uint pid)
    {
        var payload = new { v = 1, type = "GameStopped", pid };
        _ = Task.Run(() => SendBestEffort(payload));
    }

    private static void SendBestEffort(object request)
    {
        try
        {
            using var pipe = new NamedPipeClientStream(".", PipeName, PipeDirection.InOut);
            pipe.Connect(ConnectTimeoutMs);
            byte[] json = JsonSerializer.SerializeToUtf8Bytes(request);
            if (json.Length > MaxFrameBytes) return;
            byte[] lenBytes = BitConverter.GetBytes((uint)json.Length);
            pipe.Write(lenBytes, 0, 4);
            pipe.Write(json, 0, json.Length);
            pipe.Flush();
            // Read the ack (best effort — we don't use the result).
            byte[] ackLen = new byte[4];
            if (pipe.Read(ackLen, 0, 4) == 4)
            {
                int len = BitConverter.ToInt32(ackLen, 0);
                if (len > 0 && len <= MaxFrameBytes)
                {
                    byte[] ackBody = new byte[len];
                    int read = 0;
                    while (read < len)
                    {
                        int n = pipe.Read(ackBody, read, len - read);
                        if (n == 0) break;
                        read += n;
                    }
                }
            }
        }
        catch
        {
            // Guard service may not be installed or running — this is fine.
        }
    }
}
