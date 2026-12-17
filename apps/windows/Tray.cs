using System;
using System.Runtime.InteropServices;

namespace XOpc;

public sealed partial class MainWindow
{
    private const uint TrayEvent = 0x8000 + 123;
    private const uint AddIcon = 0, DeleteIcon = 2;
    private WindowProcedure? trayProcedure;
    private uint taskbarCreated;
    private TrayData tray;

    private void ConfigureTray()
    {
        tray.Window = WinRT.Interop.WindowNative.GetWindowHandle(this);
        taskbarCreated = RegisterWindowMessageW("TaskbarCreated");
        trayProcedure = TrayCallback; // Keep the managed callback alive until removal.
        if (taskbarCreated == 0 || !SetWindowSubclass(tray.Window, trayProcedure, TrayEvent, 0))
        {
            trayProcedure = null;
            return;
        }
        Closed += (_, _) =>
        {
            RemoveTrayIcon();
            RemoveWindowSubclass(tray.Window, trayProcedure, TrayEvent);
        };
    }

    private bool HideToTray()
    {
        if (trayProcedure == null || Environment.ProcessPath is not string exe) return false;
        if (tray.Icon != 0) return true;
        tray.Size = (uint)Marshal.SizeOf<TrayData>();
        tray.Id = 1;
        tray.Flags = 1 | 2 | 4; // NIF_MESSAGE | NIF_ICON | NIF_TIP
        tray.Callback = TrayEvent;
        tray.Tip = "xopc · 单击显示，右键退出";
        ExtractIconExW(exe, 0, 0, out tray.Icon, 1);
        if (tray.Icon == 0) return false;
        if (!Shell_NotifyIconW(AddIcon, ref tray))
        {
            RemoveTrayIcon();
            return false;
        }
        AppWindow.Hide();
        return true;
    }

    private void RemoveTrayIcon()
    {
        if (tray.Icon == 0) return;
        Shell_NotifyIconW(DeleteIcon, ref tray);
        DestroyIcon(tray.Icon);
        tray.Icon = 0;
    }

    private void RestoreWindow()
    {
        AppWindow.Show();
        if (AppWindow.Presenter is Microsoft.UI.Windowing.OverlappedPresenter presenter &&
            presenter.State == Microsoft.UI.Windowing.OverlappedPresenterState.Minimized)
            presenter.Restore();
        Activate();
        RemoveTrayIcon();
    }

    private nint TrayCallback(nint hwnd, uint msg, nuint wParam, nint lParam, nuint id, nuint data)
    {
        if (msg == taskbarCreated && tray.Icon != 0)
        {
            // Explorer discarded its notification icons. Never strand a hidden window.
            DispatcherQueue.TryEnqueue(() => { if (!closing && tray.Icon != 0) RestoreWindow(); });
        }
        if (msg == TrayEvent && wParam == tray.Id && tray.Icon != 0)
        {
            const int leftUp = 0x202, rightUp = 0x205;
            var click = (int)lParam;
            if (click == leftUp || click == rightUp)
                DispatcherQueue.TryEnqueue(() =>
                {
                    if (closing || tray.Icon == 0) return;
                    if (click == leftUp) { RestoreWindow(); return; }
                    var menu = CreatePopupMenu();
                    if (menu == 0 || !GetCursorPos(out var cursor))
                    {
                        if (menu != 0) DestroyMenu(menu);
                        RestoreWindow();
                        return;
                    }
                    try
                    {
                        AppendMenuW(menu, 0, 1, "显示 xopc");
                        AppendMenuW(menu, 0, 2, "退出 xopc");
                        SetForegroundWindow(hwnd);
                        var choice = TrackPopupMenu(menu, 0x102, cursor.X, cursor.Y, 0, hwnd, 0);
                        PostMessageW(hwnd, 0, 0, 0);
                        if (choice == 0 || closing) return;
                        RestoreWindow();
                        if (choice == 2) RequestExit();
                    }
                    finally { DestroyMenu(menu); }
                });
            return 0;
        }
        return DefSubclassProc(hwnd, msg, wParam, lParam);
    }

    // NOTIFYICONDATAW v2 through dwInfoFlags, excluding optional GUID and balloon icon.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct TrayData
    {
        public uint Size;
        public nint Window;
        public uint Id, Flags, Callback;
        public nint Icon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Tip;
        public uint State, StateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string? Info;
        public uint Timeout;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string? Title;
        public uint InfoFlags;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CursorPoint { public int X, Y; }
    private delegate nint WindowProcedure(nint hwnd, uint msg, nuint wp, nint lp, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool SetWindowSubclass(nint hwnd, WindowProcedure proc, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool RemoveWindowSubclass(nint hwnd, WindowProcedure proc, nuint id);
    [DllImport("comctl32.dll")] private static extern nint DefSubclassProc(nint hwnd, uint msg, nuint wp, nint lp);
    [DllImport("shell32.dll")] private static extern bool Shell_NotifyIconW(uint action, ref TrayData icon);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern uint ExtractIconExW(string path, int index, nint large, out nint small, uint count);
    [DllImport("user32.dll")] private static extern bool DestroyIcon(nint icon);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern uint RegisterWindowMessageW(string name);
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out CursorPoint point);
    [DllImport("user32.dll")] private static extern nint CreatePopupMenu();
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern bool AppendMenuW(nint menu, uint flags, nuint id, string text);
    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(nint hwnd);
    [DllImport("user32.dll")] private static extern uint TrackPopupMenu(nint menu, uint flags, int x, int y, int reserved, nint hwnd, nint rect);
    [DllImport("user32.dll")] private static extern bool PostMessageW(nint hwnd, uint msg, nuint wp, nint lp);
    [DllImport("user32.dll")] private static extern bool DestroyMenu(nint menu);
}
