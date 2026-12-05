#nullable enable
using System;
using System.IO;
using System.IO.Pipes;
using System.Buffers.Binary;
using System.Diagnostics;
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
    private const int IoTimeoutMs = 2_000;
    private const int MaxFrameBytes = 64 * 1024;

    /// <summary>Notifies Guard that a game was launched.</summary>
    public static void NotifyGameStarted(string exeHint, string profile = "balanced")
    {
        _ = Task.Run(() => SendBestEffort(CreateGameStartedPayload(exeHint, profile)));
    }

    /// <summary>Creates the launcher-to-agent GameStarted wire payload.</summary>
    private static byte[] CreateGameStartedPayload(string exeHint, string profile) =>
        JsonSerializer.SerializeToUtf8Bytes(new
        {
            v = 1,
            type = "GameStarted",
            exe_hint = exeHint,
            profile
        });

    private static void SendBestEffort(byte[] json)
        => SendBestEffort(json, PipeName);

    private static void SendBestEffort(byte[] json, string pipeName)
    {
        try
        {
            if (json.Length == 0 || json.Length > MaxFrameBytes) return;
            using var pipe = new NamedPipeClientStream(
                ".", pipeName, PipeDirection.InOut, PipeOptions.Asynchronous);
            pipe.Connect(ConnectTimeoutMs);
            pipe.ReadTimeout = IoTimeoutMs;
            pipe.WriteTimeout = IoTimeoutMs;
            byte[] lenBytes = new byte[4];
            BinaryPrimitives.WriteUInt32LittleEndian(lenBytes, (uint)json.Length);
            pipe.Write(lenBytes, 0, 4);
            pipe.Write(json, 0, json.Length);
            pipe.Flush();
            // Read the ack (best effort — we don't use the result).
            byte[] ackLen = new byte[4];
            if (ReadExactly(pipe, ackLen, ackLen.Length))
            {
                uint len = BinaryPrimitives.ReadUInt32LittleEndian(ackLen);
                if (len > 0 && len <= MaxFrameBytes)
                {
                    byte[] ackBody = new byte[(int)len];
                    _ = ReadExactly(pipe, ackBody, ackBody.Length);
                }
            }
        }
        catch (Exception error)
        {
            Trace.TraceWarning($"Optional Guard IPC request failed ({error.GetType().Name}): {error.Message}");
        }
    }

    private static bool ReadExactly(Stream stream, byte[] buffer, int count)
    {
        int offset = 0;
        while (offset < count)
        {
            int read = stream.Read(buffer, offset, count - offset);
            if (read == 0) return false;
            offset += read;
        }
        return true;
    }
}
