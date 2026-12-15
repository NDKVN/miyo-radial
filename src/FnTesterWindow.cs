using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace MiyoRadial
{
    public class FnTesterWindow : Form
    {
        private AppConfig _config;
        private InputHookManager _hookManager;
        private Action<AppConfig> _onSaved;
        private Action _onShowDemo;

        private TextBox _logBox;
        private Label _statusLabel;
        private Button _useFnBtn;
        private ComboBox _triggerCombo;

        private uint _lastCandidateVk = 0;
        private uint _lastCandidateScan = 0;

        private class TriggerOption
        {
            public string Mode { get; set; }
            public string Title { get; set; }
            public override string ToString() { return Title; }
        }

        public FnTesterWindow(AppConfig config, InputHookManager hookManager, Action<AppConfig> onSaved, Action onShowDemo)
        {
            _config = config;
            _hookManager = hookManager;
            _onSaved = onSaved;
            _onShowDemo = onShowDemo;

            Text = "Miyo Radial — Test phím Fn & Cài đặt";
            ClientSize = new Size(520, 445);
            StartPosition = FormStartPosition.CenterScreen;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            BackColor = Color.FromArgb(0x13, 0x16, 0x1F);
            ForeColor = Color.White;
            Font = new Font("Segoe UI", 9.5f);

            BuildUi();

            Load += OnFormLoaded;
            FormClosed += OnFormClosed;
        }

        private void BuildUi()
        {
            Label header = new Label();
            header.Text = "Miyo Radial Menu";
            header.Font = new Font("Segoe UI", 16f, FontStyle.Bold);
            header.ForeColor = Color.White;
            header.Location = new Point(20, 16);
            header.AutoSize = true;
            Controls.Add(header);

            Label sub = new Label();
            sub.Text = "Bấm giữ phím Fn một mình trong 1–2 giây để kiểm tra xem phần cứng máy có gửi tín hiệu lên Windows hay không.";
            sub.ForeColor = Color.FromArgb(0xCB, 0xD5, 0xE1);
            sub.Location = new Point(20, 50);
            sub.Size = new Size(480, 38);
            Controls.Add(sub);

            _statusLabel = new Label();
            _statusLabel.Text = "Đang lắng nghe tín hiệu bàn phím & HID Raw Input...";
            _statusLabel.ForeColor = Color.FromArgb(0x38, 0xBD, 0xF8);
            _statusLabel.Location = new Point(20, 92);
            _statusLabel.Size = new Size(480, 22);
            Controls.Add(_statusLabel);

            _logBox = new TextBox();
            _logBox.Multiline = true;
            _logBox.ReadOnly = true;
            _logBox.ScrollBars = ScrollBars.Vertical;
            _logBox.BackColor = Color.FromArgb(0x0B, 0x0E, 0x14);
            _logBox.ForeColor = Color.FromArgb(0xA7, 0xF3, 0xD0);
            _logBox.BorderStyle = BorderStyle.FixedSingle;
            _logBox.Font = new Font("Consolas", 9f);
            _logBox.Location = new Point(20, 118);
            _logBox.Size = new Size(480, 145);
            _logBox.Text = "[Sẵn sàng] Hãy thử bấm phím Fn...\r\n";
            Controls.Add(_logBox);

            _useFnBtn = new Button();
            _useFnBtn.Text = "Dùng phím này (Fn + Click trái)";
            _useFnBtn.Enabled = false;
            _useFnBtn.FlatStyle = FlatStyle.Flat;
            _useFnBtn.FlatAppearance.BorderSize = 0;
            _useFnBtn.BackColor = Color.FromArgb(0x10, 0xB9, 0x81);
            _useFnBtn.ForeColor = Color.White;
            _useFnBtn.Font = new Font("Segoe UI", 9.5f, FontStyle.Bold);
            _useFnBtn.Location = new Point(20, 273);
            _useFnBtn.Size = new Size(480, 34);
            _useFnBtn.Click += OnUseFnClick;
            Controls.Add(_useFnBtn);

            Label triggerLabel = new Label();
            triggerLabel.Text = "Phím tắt kích hoạt (nếu máy không gửi tín hiệu Fn):";
            triggerLabel.ForeColor = Color.FromArgb(0xE2, 0xE8, 0xF0);
            triggerLabel.Location = new Point(20, 320);
            triggerLabel.AutoSize = true;
            Controls.Add(triggerLabel);

            _triggerCombo = new ComboBox();
            _triggerCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            _triggerCombo.BackColor = Color.FromArgb(0x1E, 0x24, 0x33);
            _triggerCombo.ForeColor = Color.White;
            _triggerCombo.FlatStyle = FlatStyle.Flat;
            _triggerCombo.Location = new Point(20, 344);
            _triggerCombo.Size = new Size(480, 28);
            PopulateTriggerOptions();
            Controls.Add(_triggerCombo);

            Button demoBtn = new Button();
            demoBtn.Text = "Xem thử Radial Menu";
            demoBtn.FlatStyle = FlatStyle.Flat;
            demoBtn.FlatAppearance.BorderColor = Color.FromArgb(0x47, 0x55, 0x69);
            demoBtn.BackColor = Color.FromArgb(0x28, 0x31, 0x44);
            demoBtn.ForeColor = Color.White;
            demoBtn.Location = new Point(20, 388);
            demoBtn.Size = new Size(235, 36);
            demoBtn.Click += delegate
            {
                if (_onShowDemo != null) _onShowDemo();
            };
            Controls.Add(demoBtn);

            Button saveBtn = new Button();
            saveBtn.Text = "Lưu & Chạy ngầm";
            saveBtn.FlatStyle = FlatStyle.Flat;
            saveBtn.FlatAppearance.BorderSize = 0;
            saveBtn.BackColor = Color.FromArgb(0x02, 0x84, 0xC7);
            saveBtn.ForeColor = Color.White;
            saveBtn.Font = new Font("Segoe UI", 9.5f, FontStyle.Bold);
            saveBtn.Location = new Point(265, 388);
            saveBtn.Size = new Size(235, 36);
            saveBtn.Click += OnSaveAndHideClick;
            Controls.Add(saveBtn);
        }

        private void PopulateTriggerOptions()
        {
            _triggerCombo.Items.Clear();
            List<TriggerOption> opts = new List<TriggerOption>
            {
                new TriggerOption { Mode = "AltLeftClick", Title = "Alt + Click trái (Mặc định)" },
                new TriggerOption { Mode = "AltRightClick", Title = "Alt + Click phải" },
                new TriggerOption { Mode = "CtrlAltLeftClick", Title = "Ctrl + Alt + Click trái" },
                new TriggerOption { Mode = "TildeLeftClick", Title = "Phím ~ + Click trái" },
                new TriggerOption { Mode = "MiddleClick", Title = "Click chuột giữa (con lăn)" },
                new TriggerOption { Mode = "XButton1Click", Title = "Nút hông chuột X1" }
            };

            if (_config.FnDetected || _config.TriggerMode == "FnLeftClick")
            {
                opts.Insert(0, new TriggerOption { Mode = "FnLeftClick", Title = "Fn + Click trái (Đã nhận phím)" });
            }

            int selected = 0;
            for (int i = 0; i < opts.Count; i++)
            {
                _triggerCombo.Items.Add(opts[i]);
                if (opts[i].Mode == _config.TriggerMode) selected = i;
            }
            _triggerCombo.SelectedIndex = selected;
        }

        private void OnFormLoaded(object sender, EventArgs e)
        {
            if (_hookManager != null)
            {
                _hookManager.RawKeyObserved += OnHookRawKeyObserved;
                _hookManager.SetKeyboardHookActive(true);
            }
            RegisterRawInput(Handle);
        }

        private void OnFormClosed(object sender, FormClosedEventArgs e)
        {
            if (_hookManager != null)
            {
                _hookManager.RawKeyObserved -= OnHookRawKeyObserved;
                _hookManager.SetKeyboardHookActive(false);
            }
            if (!_config.FirstRunDone)
            {
                _config.FirstRunDone = true;
                ConfigManager.Save(_config);
            }
        }

        private void RegisterRawInput(IntPtr hwnd)
        {
            try
            {
                List<NativeMethods.RAWINPUTDEVICE> devices = new List<NativeMethods.RAWINPUTDEVICE>();
                devices.Add(new NativeMethods.RAWINPUTDEVICE { usUsagePage = 0x01, usUsage = 0x06, dwFlags = NativeMethods.RIDEV_INPUTSINK, hwndTarget = hwnd });
                devices.Add(new NativeMethods.RAWINPUTDEVICE { usUsagePage = 0x0C, usUsage = 0x01, dwFlags = NativeMethods.RIDEV_INPUTSINK, hwndTarget = hwnd });
                devices.Add(new NativeMethods.RAWINPUTDEVICE { usUsagePage = 0x01, usUsage = 0x80, dwFlags = NativeMethods.RIDEV_INPUTSINK, hwndTarget = hwnd });

                uint numDevices = 0;
                uint listSize = (uint)Marshal.SizeOf(typeof(NativeMethods.RAWINPUTDEVICELIST));
                if (NativeMethods.GetRawInputDeviceList(IntPtr.Zero, ref numDevices, listSize) == 0 && numDevices > 0)
                {
                    IntPtr ptr = Marshal.AllocHGlobal((int)(numDevices * listSize));
                    try
                    {
                        if (NativeMethods.GetRawInputDeviceList(ptr, ref numDevices, listSize) != unchecked((uint)-1))
                        {
                            HashSet<string> seen = new HashSet<string>();
                            for (int i = 0; i < numDevices; i++)
                            {
                                IntPtr itemPtr = new IntPtr(ptr.ToInt64() + i * listSize);
                                NativeMethods.RAWINPUTDEVICELIST item = (NativeMethods.RAWINPUTDEVICELIST)Marshal.PtrToStructure(
                                    itemPtr, typeof(NativeMethods.RAWINPUTDEVICELIST));
                                if (item.dwType == NativeMethods.RIM_TYPEHID)
                                {
                                    uint infoSize = (uint)Marshal.SizeOf(typeof(NativeMethods.RID_DEVICE_INFO));
                                    NativeMethods.RID_DEVICE_INFO info = new NativeMethods.RID_DEVICE_INFO();
                                    info.cbSize = infoSize;
                                    IntPtr infoPtr = Marshal.AllocHGlobal((int)infoSize);
                                    try
                                    {
                                        Marshal.StructureToPtr(info, infoPtr, false);
                                        if (NativeMethods.GetRawInputDeviceInfo(item.hDevice, NativeMethods.RIDI_DEVICEINFO, infoPtr, ref infoSize) != unchecked((uint)-1))
                                        {
                                            NativeMethods.RID_DEVICE_INFO res = (NativeMethods.RID_DEVICE_INFO)Marshal.PtrToStructure(
                                                infoPtr, typeof(NativeMethods.RID_DEVICE_INFO));
                                            if (res.hid.usUsagePage >= 0xFF00)
                                            {
                                                string key = res.hid.usUsagePage + ":" + res.hid.usUsage;
                                                if (!seen.Contains(key))
                                                {
                                                    seen.Add(key);
                                                    devices.Add(new NativeMethods.RAWINPUTDEVICE
                                                    {
                                                        usUsagePage = res.hid.usUsagePage,
                                                        usUsage = res.hid.usUsage,
                                                        dwFlags = NativeMethods.RIDEV_INPUTSINK,
                                                        hwndTarget = hwnd
                                                    });
                                                }
                                            }
                                        }
                                    }
                                    finally
                                    {
                                        Marshal.FreeHGlobal(infoPtr);
                                    }
                                }
                            }
                        }
                    }
                    finally
                    {
                        Marshal.FreeHGlobal(ptr);
                    }
                }

                NativeMethods.RegisterRawInputDevices(
                    devices.ToArray(),
                    (uint)devices.Count,
                    (uint)Marshal.SizeOf(typeof(NativeMethods.RAWINPUTDEVICE)));
            }
            catch
            {
            }
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == NativeMethods.WM_INPUT)
            {
                ProcessRawInput(m.LParam);
            }
            base.WndProc(ref m);
        }

        private void ProcessRawInput(IntPtr hRawInput)
        {
            uint size = 0;
            uint headerSize = (uint)Marshal.SizeOf(typeof(NativeMethods.RAWINPUTHEADER));
            NativeMethods.GetRawInputData(hRawInput, NativeMethods.RID_INPUT, IntPtr.Zero, ref size, headerSize);
            if (size == 0 || size > 4096) return;

            IntPtr buffer = Marshal.AllocHGlobal((int)size);
            try
            {
                if (NativeMethods.GetRawInputData(hRawInput, NativeMethods.RID_INPUT, buffer, ref size, headerSize) == size)
                {
                    NativeMethods.RAWINPUTHEADER header = (NativeMethods.RAWINPUTHEADER)Marshal.PtrToStructure(
                        buffer, typeof(NativeMethods.RAWINPUTHEADER));

                    if (header.dwType == NativeMethods.RIM_TYPEHID)
                    {
                        AppendLog("[HID Raw] Vendor/Consumer packet nhận được (dwSize=" + size + ")");
                    }
                    else if (header.dwType == NativeMethods.RIM_TYPEKEYBOARD)
                    {
                        IntPtr kbPtr = new IntPtr(buffer.ToInt64() + headerSize);
                        NativeMethods.RAWKEYBOARD kb = (NativeMethods.RAWKEYBOARD)Marshal.PtrToStructure(
                            kbPtr, typeof(NativeMethods.RAWKEYBOARD));
                        if (kb.VKey == 0xFF || kb.VKey == 0x00 || kb.MakeCode >= 0xE0)
                        {
                            AppendLog(string.Format("[RawKeyboard] VKey=0x{0:X2}, MakeCode=0x{1:X2}", kb.VKey, kb.MakeCode));
                        }
                    }
                }
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
        }

        private void OnHookRawKeyObserved(object sender, RawKeyEventArgs e)
        {
            if (!e.IsDown || IsDisposed) return;
            try
            {
                BeginInvoke(new Action(delegate
                {
                    if (IsDisposed) return;
                    string line = string.Format("[KeyDown] VK=0x{0:X2} ({0}), Scan=0x{1:X2}, Flags=0x{2:X2}",
                        e.VkCode, e.ScanCode, e.Flags);
                    AppendLog(line);

                    bool isStandardMod = (e.VkCode >= 0x10 && e.VkCode <= 0x12) ||
                                         (e.VkCode >= 0xA0 && e.VkCode <= 0xA5) ||
                                         e.VkCode == 0x5B || e.VkCode == 0x5C;

                    if (!isStandardMod)
                    {
                        _lastCandidateVk = e.VkCode;
                        _lastCandidateScan = e.ScanCode;
                        _useFnBtn.Enabled = true;
                        _useFnBtn.Text = string.Format("Dùng phím này (VK=0x{0:X2}, Scan=0x{1:X2})", e.VkCode, e.ScanCode);
                        _statusLabel.Text = "Đã bắt được tín hiệu phím! Bạn có thể bấm nút xanh để gán làm Fn.";
                        _statusLabel.ForeColor = Color.FromArgb(0x34, 0xD3, 0x99);
                    }
                }));
            }
            catch { }
        }

        private void AppendLog(string line)
        {
            if (_logBox != null && !_logBox.IsDisposed)
            {
                _logBox.AppendText(line + "\r\n");
            }
        }

        private void OnUseFnClick(object sender, EventArgs e)
        {
            if (_lastCandidateVk == 0 && _lastCandidateScan == 0) return;

            _config.FnVkCode = _lastCandidateVk;
            _config.FnScanCode = _lastCandidateScan;
            _config.FnDetected = true;
            _config.TriggerMode = "FnLeftClick";
            _config.FirstRunDone = true;

            PopulateTriggerOptions();
            ConfigManager.Save(_config);
            if (_onSaved != null) _onSaved(_config);
            ToastWindow.ShowToast("Đã gán Fn + Click trái làm phím kích hoạt!", _config.ShowToasts);
        }

        private void OnSaveAndHideClick(object sender, EventArgs e)
        {
            TriggerOption opt = _triggerCombo.SelectedItem as TriggerOption;
            if (opt != null)
            {
                _config.TriggerMode = opt.Mode;
            }
            _config.FirstRunDone = true;
            ConfigManager.Save(_config);
            if (_onSaved != null) _onSaved(_config);
            ToastWindow.ShowToast("Đã lưu cấu hình! Miyo Radial đang chạy ngầm ở khay hệ thống.", _config.ShowToasts);
            Close();
        }
    }
}
