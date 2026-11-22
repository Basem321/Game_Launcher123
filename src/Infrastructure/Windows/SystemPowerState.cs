using System;
using System.Diagnostics;
using System.Runtime.InteropServices;

namespace RadialLauncher.Infrastructure.Windows;

internal static class SystemPowerState
{
    [StructLayout(LayoutKind.Sequential)]
    private struct SystemPowerStatusNative
    {
        public byte AcLineStatus;
        public byte BatteryFlag;
        public byte BatteryLifePercent;
        public byte SystemStatusFlag;
        public uint BatteryLifeTime;
        public uint BatteryFullLifeTime;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetSystemPowerStatus(out SystemPowerStatusNative status);

    public static bool IsEnergySaverActive
    {
        get
        {
            try
            {
                if (GetSystemPowerStatus(out SystemPowerStatusNative status))
                    return status.SystemStatusFlag == 1;

                Trace.TraceWarning($"GetSystemPowerStatus failed: {Marshal.GetLastWin32Error()}");
            }
            catch (Exception ex)
            {
                Trace.TraceWarning($"Could not read energy-saver status: {ex.Message}");
            }

            return false;
        }
    }
}
