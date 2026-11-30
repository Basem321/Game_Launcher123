#nullable enable
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace RadialLauncher;

public partial class AppSettings
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DATA_BLOB
    {
        public int cbData;
        public IntPtr pbData;
    }

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CryptProtectData(
        ref DATA_BLOB pDataIn, string? szDataDescr, IntPtr pOptionalEntropy,
        IntPtr pvReserved, IntPtr pPromptStruct, int dwFlags, ref DATA_BLOB pDataOut);

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CryptUnprotectData(
        ref DATA_BLOB pDataIn, IntPtr ppszDataDescr, IntPtr pOptionalEntropy,
        IntPtr pvReserved, IntPtr pPromptStruct, int dwFlags, ref DATA_BLOB pDataOut);

    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr hMem);

    public static string ProtectString(string plainText)
    {
        if (string.IsNullOrEmpty(plainText)) return "";
        byte[] plainBytes = Encoding.UTF8.GetBytes(plainText);
        var input = new DATA_BLOB();
        var output = new DATA_BLOB();
        IntPtr inputPtr = Marshal.AllocHGlobal(plainBytes.Length);
        try
        {
            Marshal.Copy(plainBytes, 0, inputPtr, plainBytes.Length);
            input.cbData = plainBytes.Length;
            input.pbData = inputPtr;
            if (CryptProtectData(ref input, "IGDB_SECRET", IntPtr.Zero, IntPtr.Zero,
                    IntPtr.Zero, 1, ref output))
            {
                byte[] protectedBytes = new byte[output.cbData];
                Marshal.Copy(output.pbData, protectedBytes, 0, output.cbData);
                LocalFree(output.pbData);
                return Convert.ToBase64String(protectedBytes);
            }
        }
        catch { }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
        return plainText;
    }

    public static string UnprotectString(string cipherText)
    {
        if (string.IsNullOrEmpty(cipherText)) return "";
        byte[] cipherBytes;
        try { cipherBytes = Convert.FromBase64String(cipherText); }
        catch { return cipherText; }

        var input = new DATA_BLOB();
        var output = new DATA_BLOB();
        IntPtr inputPtr = Marshal.AllocHGlobal(cipherBytes.Length);
        try
        {
            Marshal.Copy(cipherBytes, 0, inputPtr, cipherBytes.Length);
            input.cbData = cipherBytes.Length;
            input.pbData = inputPtr;
            if (CryptUnprotectData(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero,
                    IntPtr.Zero, 1, ref output))
            {
                byte[] plainBytes = new byte[output.cbData];
                Marshal.Copy(output.pbData, plainBytes, 0, output.cbData);
                LocalFree(output.pbData);
                return Encoding.UTF8.GetString(plainBytes);
            }
        }
        catch { }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
        return cipherText;
    }
}
