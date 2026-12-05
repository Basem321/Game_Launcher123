#nullable enable
using System;
using System.Security.Cryptography;
using System.Runtime.InteropServices;
using System.Text;

namespace RadialLauncher;

public partial class AppSettings
{
    private const string DpapiPrefix = "dpapi:v1:";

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
            if (!CryptProtectData(ref input, "IGDB_SECRET", IntPtr.Zero, IntPtr.Zero,
                    IntPtr.Zero, 1, ref output))
                throw new CryptographicException(Marshal.GetLastWin32Error());

            byte[] protectedBytes = new byte[output.cbData];
            Marshal.Copy(output.pbData, protectedBytes, 0, output.cbData);
            return DpapiPrefix + Convert.ToBase64String(protectedBytes);
        }
        finally
        {
            FreeOutputBlob(ref output, clearContents: false);
            CryptographicOperations.ZeroMemory(plainBytes);
            ZeroFreeHGlobal(inputPtr, plainBytes.Length);
        }
    }

    public static string UnprotectString(string cipherText)
    {
        if (string.IsNullOrEmpty(cipherText)) return "";
        string encoded = cipherText;
        if (cipherText.StartsWith("dpapi:", StringComparison.Ordinal))
        {
            if (!cipherText.StartsWith(DpapiPrefix, StringComparison.Ordinal))
                throw new CryptographicException("Unsupported DPAPI secret format version.");
            encoded = cipherText[DpapiPrefix.Length..];
        }

        byte[] cipherBytes;
        try { cipherBytes = Convert.FromBase64String(encoded); }
        catch (FormatException error)
        {
            throw new CryptographicException("The stored DPAPI secret is not valid Base64.", error);
        }

        var input = new DATA_BLOB();
        var output = new DATA_BLOB();
        IntPtr inputPtr = Marshal.AllocHGlobal(cipherBytes.Length);
        try
        {
            Marshal.Copy(cipherBytes, 0, inputPtr, cipherBytes.Length);
            input.cbData = cipherBytes.Length;
            input.pbData = inputPtr;
            if (!CryptUnprotectData(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero,
                    IntPtr.Zero, 1, ref output))
                throw new CryptographicException(Marshal.GetLastWin32Error());

            byte[] plainBytes = new byte[output.cbData];
            try
            {
                Marshal.Copy(output.pbData, plainBytes, 0, output.cbData);
                return Encoding.UTF8.GetString(plainBytes);
            }
            finally
            {
                CryptographicOperations.ZeroMemory(plainBytes);
            }
        }
        finally
        {
            FreeOutputBlob(ref output, clearContents: true);
            CryptographicOperations.ZeroMemory(cipherBytes);
            ZeroFreeHGlobal(inputPtr, cipherBytes.Length);
        }
    }

    private static void ZeroFreeHGlobal(IntPtr pointer, int length)
    {
        if (pointer == IntPtr.Zero) return;
        if (length > 0)
        {
            byte[] zeros = new byte[length];
            Marshal.Copy(zeros, 0, pointer, zeros.Length);
            CryptographicOperations.ZeroMemory(zeros);
        }
        Marshal.FreeHGlobal(pointer);
    }

    private static void FreeOutputBlob(ref DATA_BLOB blob, bool clearContents)
    {
        if (blob.pbData == IntPtr.Zero) return;
        if (clearContents && blob.cbData > 0)
        {
            byte[] zeros = new byte[blob.cbData];
            Marshal.Copy(zeros, 0, blob.pbData, zeros.Length);
            CryptographicOperations.ZeroMemory(zeros);
        }
        LocalFree(blob.pbData);
        blob.pbData = IntPtr.Zero;
        blob.cbData = 0;
    }
}
