using System;
using System.Runtime.InteropServices;

namespace RadialLauncher
{
    internal static class Native
    {
        [DllImport("user32.dll")]
        internal static extern IntPtr GetForegroundWindow();

        // Natural (Explorer-style) ordering: "Item 2" < "Item 10"
        [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
        internal static extern int StrCmpLogicalW(string a, string b);

        // ------------------------------------------------------------------
        // DPI
        // ------------------------------------------------------------------
        [StructLayout(LayoutKind.Sequential)]
        internal struct POINT
        {
            public int X;
            public int Y;
        }

        [DllImport("user32.dll", SetLastError = true)]
        internal static extern uint GetDpiForPoint(POINT pt);

        internal static double GetDpiScaleForPoint(int x, int y)
        {
            try
            {
                uint dpi = GetDpiForPoint(new POINT { X = x, Y = y });
                if (dpi > 0) return dpi / 96.0;
            }
            catch { }
            return DpiScale;
        }

        static double _scale;

        internal static double DpiScale
        {
            get
            {
                if (_scale <= 0)
                {
                    double dpi = 96;
                    System.Drawing.Graphics g = null;
                    try
                    {
                        g = System.Drawing.Graphics.FromHwnd(IntPtr.Zero);
                        dpi = g.DpiX;
                    }
                    catch { }
                    finally { if (g != null) g.Dispose(); }
                    _scale = dpi <= 0 ? 1 : dpi / 96.0;
                }
                return _scale;
            }
        }

        // ------------------------------------------------------------------
        // Shell icons (works for exe, lnk, url, folders, anything the shell knows)
        // ------------------------------------------------------------------
        const uint SHGFI_ICON = 0x000000100;
        const uint SHGFI_LARGEICON = 0x000000000;

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        internal struct SHFILEINFOW
        {
            public IntPtr hIcon;
            public int iIcon;
            public uint dwAttributes;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)]
            public string szDisplayName;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)]
            public string szTypeName;
        }

        [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
        internal static extern IntPtr SHGetFileInfo(string pszPath, uint dwFileAttributes,
            ref SHFILEINFOW psfi, uint cbSizeFileInfo, uint uFlags);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        internal static extern uint PrivateExtractIcons(string szFileName, int nIconIndex,
            int cxIcon, int cyIcon, IntPtr[] phicon, uint[] piconid, uint nIcons, uint flags);

        [DllImport("user32.dll")]
        internal static extern bool DestroyIcon(IntPtr hIcon);

        internal static IntPtr SHGetIconHandle(string path)
        {
            SHFILEINFOW info = new SHFILEINFOW();
            IntPtr cb = (IntPtr)Marshal.SizeOf(typeof(SHFILEINFOW));
            IntPtr res = SHGetFileInfo(path, 0, ref info, (uint)cb.ToInt32(), SHGFI_ICON | SHGFI_LARGEICON);
            if (res == IntPtr.Zero || info.hIcon == IntPtr.Zero) return IntPtr.Zero;
            return info.hIcon;
        }

        // ------------------------------------------------------------------
        // Window style (hide the overlay from Alt-Tab)
        // ------------------------------------------------------------------
        const int GWL_EXSTYLE = -20;
        const long WS_EX_TOOLWINDOW = 0x00000080L;
        const long WS_EX_TRANSPARENT = 0x00000020L;
        const long WS_EX_NOACTIVATE = 0x08000000L;

        [DllImport("user32.dll", EntryPoint = "GetWindowLong")]
        static extern int GetWindowLong32(IntPtr hWnd, int nIndex);

        [DllImport("user32.dll", EntryPoint = "GetWindowLongPtr")]
        static extern IntPtr GetWindowLongPtr64(IntPtr hWnd, int nIndex);

        [DllImport("user32.dll", EntryPoint = "SetWindowLong")]
        static extern int SetWindowLong32(IntPtr hWnd, int nIndex, int dwNewLong);

        [DllImport("user32.dll", EntryPoint = "SetWindowLongPtr")]
        static extern IntPtr SetWindowLongPtr64(IntPtr hWnd, int nIndex, IntPtr dwNewLong);

        static long GetWindowStyle(IntPtr hWnd)
        {
            if (IntPtr.Size == 4) return GetWindowLong32(hWnd, GWL_EXSTYLE);
            return GetWindowLongPtr64(hWnd, GWL_EXSTYLE).ToInt64();
        }

        static void SetWindowStyle(IntPtr hWnd, long value)
        {
            if (IntPtr.Size == 4) SetWindowLong32(hWnd, GWL_EXSTYLE, (int)value);
            else SetWindowLongPtr64(hWnd, GWL_EXSTYLE, new IntPtr(value));
        }

        internal static void MakeToolWindow(IntPtr hWnd)
        {
            long ex = GetWindowStyle(hWnd);
            SetWindowStyle(hWnd, ex | WS_EX_TOOLWINDOW);
        }

        internal static void MakeClickThrough(IntPtr hWnd)
        {
            long ex = GetWindowStyle(hWnd);
            SetWindowStyle(hWnd, ex | WS_EX_TRANSPARENT);
        }

        internal static void MakeNoActivate(IntPtr hWnd)
        {
            long ex = GetWindowStyle(hWnd);
            SetWindowStyle(hWnd, ex | WS_EX_NOACTIVATE);
        }
    }
}
