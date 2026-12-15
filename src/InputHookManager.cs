using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace MiyoRadial
{
    public class TriggerEventArgs : EventArgs
    {
        public int PhysX { get; set; }
        public int PhysY { get; set; }
        public IntPtr Hwnd { get; set; }
    }

    public class RawKeyEventArgs : EventArgs
    {
        public uint VkCode { get; set; }
        public uint ScanCode { get; set; }
        public uint Flags { get; set; }
        public bool IsDown { get; set; }
    }

    public class InputHookManager : IDisposable
    {
        private IntPtr _mouseHook = IntPtr.Zero;
        private IntPtr _keyboardHook = IntPtr.Zero;

        // Keep delegate references alive for the lifetime of the hook
        private NativeMethods.LowLevelProc _mouseProc;
        private NativeMethods.LowLevelProc _keyboardProc;

        private AppConfig _config;
        private volatile bool _isFnHeld = false;
        private volatile bool _swallowedTriggerDown = false;
        private volatile bool _forceKeyboardHook = false;

        public Func<bool> IsMenuVisibleCheck { get; set; }
        public Func<IntPtr> GetMenuHwnd { get; set; }

        public bool AreHooksInstalled
        {
            get
            {
                bool needKb = _config != null && _config.TriggerMode == "FnLeftClick";
                return _mouseHook != IntPtr.Zero && (!needKb || _keyboardHook != IntPtr.Zero);
            }
        }

        public event EventHandler<TriggerEventArgs> TriggerPressed;
        public event EventHandler<TriggerEventArgs> TriggerReleased;
        public event EventHandler<RawKeyEventArgs> RawKeyObserved;
        public event EventHandler ClickedOutside;

        public InputHookManager(AppConfig config)
        {
            _config = config;
            _mouseProc = MouseHookCallback;
            _keyboardProc = KeyboardHookCallback;
        }

        public void UpdateConfig(AppConfig config)
        {
            _config = config;
            RefreshKeyboardHook();
        }

        public void SetKeyboardHookActive(bool active)
        {
            _forceKeyboardHook = active;
            RefreshKeyboardHook();
        }

        public void Install()
        {
            using (Process curProcess = Process.GetCurrentProcess())
            using (ProcessModule curModule = curProcess.MainModule)
            {
                IntPtr hMod = NativeMethods.GetModuleHandle(curModule.ModuleName);
                _mouseHook = NativeMethods.SetWindowsHookEx(NativeMethods.WH_MOUSE_LL, _mouseProc, hMod, 0);
            }
            RefreshKeyboardHook();
        }

        private void RefreshKeyboardHook()
        {
            bool shouldBeActive = _forceKeyboardHook || (_config != null && _config.TriggerMode == "FnLeftClick");
            if (shouldBeActive && _keyboardHook == IntPtr.Zero)
            {
                using (Process curProcess = Process.GetCurrentProcess())
                using (ProcessModule curModule = curProcess.MainModule)
                {
                    IntPtr hMod = NativeMethods.GetModuleHandle(curModule.ModuleName);
                    _keyboardHook = NativeMethods.SetWindowsHookEx(NativeMethods.WH_KEYBOARD_LL, _keyboardProc, hMod, 0);
                }
            }
            else if (!shouldBeActive && _keyboardHook != IntPtr.Zero)
            {
                NativeMethods.UnhookWindowsHookEx(_keyboardHook);
                _keyboardHook = IntPtr.Zero;
                _isFnHeld = false;
            }
        }

        private IntPtr KeyboardHookCallback(int nCode, IntPtr wParam, IntPtr lParam)
        {
            if (nCode >= 0)
            {
                int msg = wParam.ToInt32();
                bool isDown = (msg == NativeMethods.WM_KEYDOWN || msg == NativeMethods.WM_SYSKEYDOWN);
                bool isUp = (msg == NativeMethods.WM_KEYUP || msg == NativeMethods.WM_SYSKEYUP);

                if (isDown || isUp)
                {
                    NativeMethods.KBDLLHOOKSTRUCT kb = (NativeMethods.KBDLLHOOKSTRUCT)Marshal.PtrToStructure(
                        lParam, typeof(NativeMethods.KBDLLHOOKSTRUCT));

                    if (_config != null && (_config.FnVkCode != 0 || _config.FnScanCode != 0))
                    {
                        bool matchVk = (_config.FnVkCode != 0 && kb.vkCode == _config.FnVkCode);
                        bool matchScan = (_config.FnScanCode != 0 && kb.scanCode == _config.FnScanCode);
                        if (matchVk || matchScan)
                        {
                            _isFnHeld = isDown;
                        }
                    }

                    EventHandler<RawKeyEventArgs> handler = RawKeyObserved;
                    if (handler != null)
                    {
                        RawKeyEventArgs args = new RawKeyEventArgs
                        {
                            VkCode = kb.vkCode,
                            ScanCode = kb.scanCode,
                            Flags = kb.flags,
                            IsDown = isDown
                        };
                        ThreadPool.QueueUserWorkItem(delegate { handler(this, args); });
                    }
                }
            }
            return NativeMethods.CallNextHookEx(_keyboardHook, nCode, wParam, lParam);
        }

        private IntPtr MouseHookCallback(int nCode, IntPtr wParam, IntPtr lParam)
        {
            if (nCode >= 0 && _config != null)
            {
                int msg = wParam.ToInt32();

                // Fast-path: ignore WM_MOUSEMOVE completely with zero marshaling or allocations
                if (msg == NativeMethods.WM_MOUSEMOVE)
                {
                    return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
                }

                bool menuVisible = IsMenuVisibleCheck != null && IsMenuVisibleCheck();

                if (!menuVisible)
                {
                    if (_swallowedTriggerDown && IsTriggerMouseUp(msg))
                    {
                        _swallowedTriggerDown = false;
                        return (IntPtr)1;
                    }

                    // Check message ID and modifier BEFORE marshaling lParam
                    if (!IsTriggerMouseDownMsg(msg) || !IsModifierActive())
                    {
                        return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
                    }

                    NativeMethods.MSLLHOOKSTRUCT ms = (NativeMethods.MSLLHOOKSTRUCT)Marshal.PtrToStructure(
                        lParam, typeof(NativeMethods.MSLLHOOKSTRUCT));

                    if (_config.TriggerMode == "XButton1Click")
                    {
                        uint xbutton = (ms.mouseData >> 16) & 0xFFFF;
                        if (xbutton != 1)
                        {
                            return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
                        }
                    }

                    IntPtr hwnd = NativeMethods.WindowFromPoint(ms.pt);
                    if (ExplorerFileResolver.IsExplorerFileView(hwnd))
                    {
                        _swallowedTriggerDown = true;
                        int px = ms.pt.X;
                        int py = ms.pt.Y;
                        EventHandler<TriggerEventArgs> handler = TriggerPressed;
                        if (handler != null)
                        {
                            ThreadPool.QueueUserWorkItem(delegate
                            {
                                handler(this, new TriggerEventArgs { PhysX = px, PhysY = py, Hwnd = hwnd });
                            });
                        }
                        return (IntPtr)1;
                    }
                }
                else
                {
                    if (_swallowedTriggerDown && IsTriggerMouseUp(msg))
                    {
                        _swallowedTriggerDown = false;
                        NativeMethods.MSLLHOOKSTRUCT ms = (NativeMethods.MSLLHOOKSTRUCT)Marshal.PtrToStructure(
                            lParam, typeof(NativeMethods.MSLLHOOKSTRUCT));
                        int px = ms.pt.X;
                        int py = ms.pt.Y;
                        EventHandler<TriggerEventArgs> handler = TriggerReleased;
                        if (handler != null)
                        {
                            ThreadPool.QueueUserWorkItem(delegate
                            {
                                handler(this, new TriggerEventArgs { PhysX = px, PhysY = py, Hwnd = IntPtr.Zero });
                            });
                        }
                        return (IntPtr)1;
                    }
                    else if (msg == NativeMethods.WM_LBUTTONDOWN || msg == NativeMethods.WM_RBUTTONDOWN)
                    {
                        NativeMethods.MSLLHOOKSTRUCT ms = (NativeMethods.MSLLHOOKSTRUCT)Marshal.PtrToStructure(
                            lParam, typeof(NativeMethods.MSLLHOOKSTRUCT));
                        IntPtr rootAtPt = NativeMethods.GetAncestor(NativeMethods.WindowFromPoint(ms.pt), NativeMethods.GA_ROOT);
                        IntPtr menuHwnd = GetMenuHwnd != null ? GetMenuHwnd() : IntPtr.Zero;
                        if (menuHwnd != IntPtr.Zero && rootAtPt != menuHwnd)
                        {
                            EventHandler outHandler = ClickedOutside;
                            if (outHandler != null)
                            {
                                ThreadPool.QueueUserWorkItem(delegate { outHandler(this, EventArgs.Empty); });
                            }
                        }
                    }
                }
            }
            return NativeMethods.CallNextHookEx(_mouseHook, nCode, wParam, lParam);
        }

        private bool IsTriggerMouseDownMsg(int msg)
        {
            string mode = _config.TriggerMode;
            if (mode == "AltRightClick") return msg == NativeMethods.WM_RBUTTONDOWN;
            if (mode == "MiddleClick") return msg == NativeMethods.WM_MBUTTONDOWN;
            if (mode == "XButton1Click") return msg == NativeMethods.WM_XBUTTONDOWN;
            return msg == NativeMethods.WM_LBUTTONDOWN;
        }

        private bool IsTriggerMouseUp(int msg)
        {
            string mode = _config.TriggerMode;
            if (mode == "AltRightClick") return msg == NativeMethods.WM_RBUTTONUP;
            if (mode == "MiddleClick") return msg == NativeMethods.WM_MBUTTONUP;
            if (mode == "XButton1Click") return msg == NativeMethods.WM_XBUTTONUP;
            return msg == NativeMethods.WM_LBUTTONUP;
        }

        private bool IsModifierActive()
        {
            string mode = _config.TriggerMode;
            if (mode == "FnLeftClick")
            {
                return _isFnHeld;
            }
            if (mode == "AltLeftClick" || mode == "AltRightClick")
            {
                return (NativeMethods.GetAsyncKeyState(NativeMethods.VK_MENU) & 0x8000) != 0;
            }
            if (mode == "CtrlAltLeftClick")
            {
                bool ctrl = (NativeMethods.GetAsyncKeyState(NativeMethods.VK_CONTROL) & 0x8000) != 0;
                bool alt = (NativeMethods.GetAsyncKeyState(NativeMethods.VK_MENU) & 0x8000) != 0;
                return ctrl && alt;
            }
            if (mode == "TildeLeftClick")
            {
                return (NativeMethods.GetAsyncKeyState(NativeMethods.VK_OEM_3) & 0x8000) != 0;
            }
            if (mode == "MiddleClick" || mode == "XButton1Click")
            {
                return true;
            }
            return false;
        }

        public void Dispose()
        {
            if (_mouseHook != IntPtr.Zero)
            {
                NativeMethods.UnhookWindowsHookEx(_mouseHook);
                _mouseHook = IntPtr.Zero;
            }
            if (_keyboardHook != IntPtr.Zero)
            {
                NativeMethods.UnhookWindowsHookEx(_keyboardHook);
                _keyboardHook = IntPtr.Zero;
            }
        }
    }
}
