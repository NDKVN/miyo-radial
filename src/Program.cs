using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace MiyoRadial
{
    public static class Program
    {
        private static Mutex _singleInstanceMutex;
        private static AppConfig _config;
        private static InputHookManager _hookManager;
        private static RadialMenuWindow _radialWindow;
        private static FnTesterWindow _fnTesterWindow;
        private static NotifyIcon _trayIcon;
        private static IntPtr _trayIconHandle = IntPtr.Zero;
        private static ToolStripMenuItem _startupItem;
        private static ToolStripMenuItem _smartSliceItem;
        private static ToolStripMenuItem _soundItem;
        private static ToolStripMenuItem[] _themeItems;
        private static Control _uiControl;

        private const string StartupRegKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const string StartupAppName = "MiyoRadial";
        private static readonly object _logLock = new object();

        public static string LogPath
        {
            get { return Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "miyo.log"); }
        }

        public static void Log(string msg)
        {
            try
            {
                lock (_logLock)
                {
                    string line = string.Format("[{0:HH:mm:ss.fff}] {1}{2}", DateTime.Now, msg, Environment.NewLine);
                    File.AppendAllText(LogPath, line, Encoding.UTF8);
                }
            }
            catch { }
        }

        [STAThread]
        public static int Main(string[] args)
        {
            NativeMethods.EnablePerMonitorDpi();

            bool isSelfTest = false;
            bool openFnTest = false;
            bool silentStart = false;
            for (int i = 0; i < args.Length; i++)
            {
                if (string.Equals(args[i], "--self-test", StringComparison.OrdinalIgnoreCase))
                {
                    isSelfTest = true;
                }
                else if (string.Equals(args[i], "--test-fn", StringComparison.OrdinalIgnoreCase))
                {
                    openFnTest = true;
                }
                else if (string.Equals(args[i], "--silent", StringComparison.OrdinalIgnoreCase))
                {
                    silentStart = true;
                }
            }

            if (isSelfTest)
            {
                return RunSelfTest();
            }

            bool createdNew;
            _singleInstanceMutex = new Mutex(true, "MiyoRadialMenu_SingleInstance", out createdNew);
            if (!createdNew)
            {
                MessageBox.Show(
                    "Miyo Radial đang chạy ở khay hệ thống (góc dưới bên phải màn hình).",
                    "Miyo Radial",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information);
                return 0;
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            _config = ConfigManager.Load();
            try
            {
                if (File.Exists(LogPath) && new FileInfo(LogPath).Length > 65536)
                {
                    File.WriteAllText(LogPath, "", Encoding.UTF8);
                }
            }
            catch { }
            Log("MiyoRadial starting. TriggerMode=" + _config.TriggerMode);

            if (!_config.AutoStartConfigured)
            {
                EnableStartupQuiet();
                _config.AutoStartConfigured = true;
                ConfigManager.Save(_config);
            }

            ExplorerFileResolver.Logger = Log;

            // Hidden UI control for cross-thread marshaling onto STA WinForms message loop
            _uiControl = new Control();
            IntPtr dummy = _uiControl.Handle;
            ToastWindow.SetUiInvoker(_uiControl);

            _radialWindow = new RadialMenuWindow(_config);
            _radialWindow.ActionSelected += delegate(SliceConfig slice, string path)
            {
                Log("ActionSelected: " + slice.Action + " -> " + path);
                FileActions.Execute(slice, path, _config.ShowToasts);
            };

            _hookManager = new InputHookManager(_config);
            _hookManager.IsMenuVisibleCheck = delegate
            {
                return _radialWindow != null && !_radialWindow.IsDisposed && _radialWindow.Visible;
            };
            _hookManager.GetMenuHwnd = delegate
            {
                return _radialWindow != null ? _radialWindow.GetWindowHandle() : IntPtr.Zero;
            };
            _hookManager.TriggerPressed += OnTriggerPressed;
            _hookManager.TriggerReleased += OnTriggerReleased;
            _hookManager.ClickedOutside += delegate
            {
                UiBeginInvoke(delegate
                {
                    if (_radialWindow != null) _radialWindow.HideMenu();
                });
            };
            _hookManager.Install();
            Log("HooksInstalled=" + _hookManager.AreHooksInstalled);

            SetupTrayIcon();

            ThreadPool.QueueUserWorkItem(delegate
            {
                Thread.Sleep(400);
                ExplorerFileResolver.Warmup();
            });

            if (openFnTest)
            {
                ShowFnTester();
            }
            else if (!silentStart)
            {
                ToastWindow.ShowToast("Miyo Radial đang chạy ngầm (" + GetTriggerDisplayName(_config.TriggerMode) + ")", _config.ShowToasts, 1800);
            }

            Application.Run();

            Cleanup();
            return 0;
        }

        private static void UiBeginInvoke(Action action)
        {
            if (_uiControl == null || _uiControl.IsDisposed) return;
            try { _uiControl.BeginInvoke(action); } catch { }
        }

        private static void OnTriggerPressed(object sender, TriggerEventArgs e)
        {
            Log(string.Format("TriggerPressed at ({0},{1}) hwnd={2}", e.PhysX, e.PhysY, e.Hwnd));
            string resolvedPath = ExplorerFileResolver.ResolveFileAtPoint(e.PhysX, e.PhysY, e.Hwnd);
            Log("ResolvedPath=" + (resolvedPath ?? "<null>"));
            if (string.IsNullOrEmpty(resolvedPath))
            {
                return;
            }

            UiBeginInvoke(delegate
            {
                if (_radialWindow != null && !_radialWindow.IsDisposed)
                {
                    _radialWindow.ShowAt(e.PhysX, e.PhysY, resolvedPath);
                }
            });
        }

        private static void OnTriggerReleased(object sender, TriggerEventArgs e)
        {
            UiBeginInvoke(delegate
            {
                if (_radialWindow != null && !_radialWindow.IsDisposed && _radialWindow.Visible)
                {
                    _radialWindow.HandleExternalRelease(e.PhysX, e.PhysY);
                }
            });
        }

        private static void SetupTrayIcon()
        {
            _trayIcon = new NotifyIcon();
            _trayIcon.Icon = CreateRadialTrayIcon();
            _trayIcon.Text = "Miyo Radial (" + GetTriggerDisplayName(_config.TriggerMode) + ")";
            _trayIcon.Visible = true;

            ContextMenuStrip menu = new ContextMenuStrip();

            ToolStripMenuItem fnItem = new ToolStripMenuItem("Test phím Fn / Đổi phím tắt...");
            fnItem.Click += delegate { UiBeginInvoke(ShowFnTester); };
            menu.Items.Add(fnItem);

            ToolStripMenuItem demoItem = new ToolStripMenuItem("Xem thử Radial Menu (Demo)");
            demoItem.Click += delegate { UiBeginInvoke(ShowDemoRadial); };
            menu.Items.Add(demoItem);

            menu.Items.Add(new ToolStripSeparator());

            ToolStripMenuItem themeMenu = new ToolStripMenuItem("Giao diện (Theme)");
            string[] themeKeys = new string[] { "CyberNeon", "SakuraGlow", "MatrixHacker", "FrostedLight" };
            string[] themeNames = new string[] { "Cyber Neon", "Sakura Glow", "Matrix Hacker", "Frosted Light" };
            _themeItems = new ToolStripMenuItem[themeKeys.Length];
            for (int i = 0; i < themeKeys.Length; i++)
            {
                string tKey = themeKeys[i];
                string tName = themeNames[i];
                ToolStripMenuItem ti = new ToolStripMenuItem(tName);
                ti.Checked = string.Equals(_config.Theme ?? "CyberNeon", tKey, StringComparison.OrdinalIgnoreCase);
                ti.Click += delegate { SelectTheme(tKey, tName); };
                _themeItems[i] = ti;
                themeMenu.DropDownItems.Add(ti);
            }
            menu.Items.Add(themeMenu);

            _smartSliceItem = new ToolStripMenuItem("Ô thông minh theo loại file");
            _smartSliceItem.Checked = _config.SmartContextSlice;
            _smartSliceItem.Click += delegate
            {
                _config.SmartContextSlice = !_config.SmartContextSlice;
                _smartSliceItem.Checked = _config.SmartContextSlice;
                ConfigManager.Save(_config);
                _radialWindow.UpdateConfig(_config);
                ToastWindow.ShowToast(_config.SmartContextSlice ? "Đã bật Ô thông minh theo loại file" : "Đã tắt Ô thông minh", _config.ShowToasts);
            };
            menu.Items.Add(_smartSliceItem);

            _soundItem = new ToolStripMenuItem("Âm thanh hiệu ứng");
            _soundItem.Checked = _config.EnableSounds;
            _soundItem.Click += delegate
            {
                _config.EnableSounds = !_config.EnableSounds;
                _soundItem.Checked = _config.EnableSounds;
                ConfigManager.Save(_config);
                if (_config.EnableSounds) SoundFx.PlaySelect(true);
                ToastWindow.ShowToast(_config.EnableSounds ? "Đã bật âm thanh hiệu ứng" : "Đã tắt âm thanh hiệu ứng", _config.ShowToasts);
            };
            menu.Items.Add(_soundItem);

            menu.Items.Add(new ToolStripSeparator());

            ToolStripMenuItem openCfgItem = new ToolStripMenuItem("Mở cấu hình (config.json)");
            openCfgItem.Click += delegate
            {
                try
                {
                    if (!File.Exists(ConfigManager.ConfigPath)) ConfigManager.Save(_config);
                    Process.Start(new ProcessStartInfo("notepad.exe", "\"" + ConfigManager.ConfigPath + "\"") { UseShellExecute = true });
                }
                catch { }
            };
            menu.Items.Add(openCfgItem);

            ToolStripMenuItem reloadCfgItem = new ToolStripMenuItem("Tải lại cấu hình");
            reloadCfgItem.Click += delegate
            {
                UiBeginInvoke(delegate
                {
                    _config = ConfigManager.Load();
                    _hookManager.UpdateConfig(_config);
                    _radialWindow.UpdateConfig(_config);
                    if (_trayIcon != null) _trayIcon.Text = "Miyo Radial (" + GetTriggerDisplayName(_config.TriggerMode) + ")";
                    ToastWindow.ShowToast("Đã tải lại config.json", _config.ShowToasts);
                });
            };
            menu.Items.Add(reloadCfgItem);

            _startupItem = new ToolStripMenuItem("Khởi động cùng Windows");
            _startupItem.Checked = IsStartupEnabled();
            _startupItem.Click += delegate { ToggleStartup(); };
            menu.Items.Add(_startupItem);

            menu.Items.Add(new ToolStripSeparator());

            ToolStripMenuItem exitItem = new ToolStripMenuItem("Thoát");
            exitItem.Click += delegate
            {
                UiBeginInvoke(delegate { Application.ExitThread(); });
            };
            menu.Items.Add(exitItem);

            _trayIcon.ContextMenuStrip = menu;
            _trayIcon.DoubleClick += delegate { UiBeginInvoke(ShowFnTester); };
        }

        private static void SelectTheme(string themeKey, string themeName)
        {
            _config.Theme = themeKey;
            ConfigManager.Save(_config);
            _radialWindow.UpdateConfig(_config);

            string[] keys = new string[] { "CyberNeon", "SakuraGlow", "MatrixHacker", "FrostedLight" };
            if (_themeItems != null)
            {
                for (int i = 0; i < _themeItems.Length && i < keys.Length; i++)
                {
                    _themeItems[i].Checked = string.Equals(keys[i], themeKey, StringComparison.OrdinalIgnoreCase);
                }
            }
            SoundFx.PlaySelect(_config.EnableSounds);
            ToastWindow.ShowToast("Đã đổi giao diện: " + themeName, _config.ShowToasts);
        }

        private static void ShowFnTester()
        {
            if (_fnTesterWindow != null && !_fnTesterWindow.IsDisposed && _fnTesterWindow.Visible)
            {
                _fnTesterWindow.Activate();
                return;
            }
            _fnTesterWindow = new FnTesterWindow(
                _config,
                _hookManager,
                delegate(AppConfig updated)
                {
                    _config = updated;
                    _hookManager.UpdateConfig(_config);
                    _radialWindow.UpdateConfig(_config);
                    if (_trayIcon != null) _trayIcon.Text = "Miyo Radial (" + GetTriggerDisplayName(_config.TriggerMode) + ")";
                },
                ShowDemoRadial);
            _fnTesterWindow.FormClosed += delegate
            {
                if (_fnTesterWindow != null)
                {
                    _fnTesterWindow.Dispose();
                    _fnTesterWindow = null;
                }
            };
            _fnTesterWindow.Show();
            _fnTesterWindow.Activate();
        }

        private static void ShowDemoRadial()
        {
            Rectangle bounds = Screen.PrimaryScreen.Bounds;
            int cx = bounds.Left + bounds.Width / 2;
            int cy = bounds.Top + bounds.Height / 2;
            string demoPath = ConfigManager.ConfigPath;
            if (!File.Exists(demoPath)) ConfigManager.Save(_config);
            _radialWindow.ShowAt(cx, cy, demoPath);
        }

        private static string GetTriggerDisplayName(string mode)
        {
            if (mode == "FnLeftClick") return "Fn + Click trái";
            if (mode == "AltRightClick") return "Alt + Click phải";
            if (mode == "CtrlAltLeftClick") return "Ctrl+Alt + Click trái";
            if (mode == "TildeLeftClick") return "~ + Click trái";
            if (mode == "MiddleClick") return "Click chuột giữa";
            if (mode == "XButton1Click") return "Nút hông X1";
            return "Alt + Click trái";
        }

        private static void EnableStartupQuiet()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(StartupRegKey, true))
                {
                    if (key == null) return;
                    string exePath = Process.GetCurrentProcess().MainModule.FileName;
                    key.SetValue(StartupAppName, "\"" + exePath + "\" --silent");
                }
            }
            catch { }
        }

        private static bool IsStartupEnabled()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(StartupRegKey, false))
                {
                    if (key == null) return false;
                    object val = key.GetValue(StartupAppName);
                    return val != null;
                }
            }
            catch { return false; }
        }

        private static void ToggleStartup()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(StartupRegKey, true))
                {
                    if (key == null) return;
                    if (IsStartupEnabled())
                    {
                        key.DeleteValue(StartupAppName, false);
                        _startupItem.Checked = false;
                        ToastWindow.ShowToast("Đã tắt khởi động cùng Windows", _config.ShowToasts);
                    }
                    else
                    {
                        string exePath = Process.GetCurrentProcess().MainModule.FileName;
                        key.SetValue(StartupAppName, "\"" + exePath + "\" --silent");
                        _startupItem.Checked = true;
                        ToastWindow.ShowToast("Đã bật khởi động cùng Windows", _config.ShowToasts);
                    }
                }
            }
            catch { }
        }

        private static Icon CreateRadialTrayIcon()
        {
            using (Bitmap bmp = new Bitmap(32, 32))
            {
                using (Graphics g = Graphics.FromImage(bmp))
                {
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.Clear(Color.Transparent);

                    using (Pen arcPen = new Pen(Color.FromArgb(56, 189, 248), 5.0f))
                    {
                        g.DrawArc(arcPen, 4, 4, 24, 24, -125, 70);
                        g.DrawArc(arcPen, 4, 4, 24, 24, -35, 70);
                        g.DrawArc(arcPen, 4, 4, 24, 24, 55, 70);
                        g.DrawArc(arcPen, 4, 4, 24, 24, 145, 70);
                    }

                    using (SolidBrush centerBrush = new SolidBrush(Color.White))
                    {
                        g.FillEllipse(centerBrush, 12, 12, 8, 8);
                    }
                }
                _trayIconHandle = bmp.GetHicon();
                return Icon.FromHandle(_trayIconHandle);
            }
        }

        private static void Cleanup()
        {
            if (_hookManager != null) _hookManager.Dispose();
            if (_radialWindow != null && !_radialWindow.IsDisposed) _radialWindow.Dispose();
            if (_uiControl != null && !_uiControl.IsDisposed) _uiControl.Dispose();
            if (_trayIcon != null)
            {
                _trayIcon.Visible = false;
                _trayIcon.Dispose();
            }
            if (_trayIconHandle != IntPtr.Zero)
            {
                NativeMethods.DestroyIcon(_trayIconHandle);
                _trayIconHandle = IntPtr.Zero;
            }
            if (_singleInstanceMutex != null)
            {
                try { _singleInstanceMutex.ReleaseMutex(); } catch { }
                _singleInstanceMutex.Dispose();
            }
        }

        private static int RunSelfTest()
        {
            string logPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "self_test.log");
            try
            {
                AppConfig cfg = ConfigManager.Load();
                if (cfg == null || cfg.Slices == null || cfg.Slices.Count != 4)
                {
                    throw new Exception("Config load failed or slice count != 4");
                }
                ConfigManager.Save(cfg);

                // Verify WinForms GDI+ UpdateLayeredWindow radial menu across all 4 themes + toast + SoundFx
                SoundFx.PlayHover(false);
                string[] allThemes = new string[] { "CyberNeon", "SakuraGlow", "MatrixHacker", "FrostedLight" };
                using (RadialMenuWindow win = new RadialMenuWindow(cfg))
                {
                    for (int i = 0; i < allThemes.Length; i++)
                    {
                        cfg.Theme = allThemes[i];
                        win.UpdateConfig(cfg);
                        win.RenderAndPresent();
                    }
                }
                using (ToastWindow toast = new ToastWindow("Self-test toast"))
                {
                }

                // Verify ZIP creation + extraction + duplicate + Image->PDF on temp files
                string tempDir = Path.Combine(Path.GetTempPath(), "MiyoRadialSelfTest_" + Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(tempDir);
                string sampleFile = Path.Combine(tempDir, "sample.txt");
                File.WriteAllText(sampleFile, "Miyo Radial Self Test");
                string zipPath = FileActions.CreateZipArchive(sampleFile);
                if (!File.Exists(zipPath))
                {
                    throw new Exception("Zip file was not created");
                }
                string extractedDir = FileActions.ExtractZipArchive(zipPath);
                if (!Directory.Exists(extractedDir))
                {
                    throw new Exception("Extracted directory was not created");
                }
                string dupPath = FileActions.DuplicateFile(sampleFile);
                if (!File.Exists(dupPath))
                {
                    throw new Exception("Duplicated file was not created");
                }

                // Verify Image -> PDF via Pillow
                string sampleImg = Path.Combine(tempDir, "sample.png");
                using (Bitmap imgBmp = new Bitmap(64, 64))
                using (Graphics gImg = Graphics.FromImage(imgBmp))
                {
                    gImg.Clear(Color.DeepSkyBlue);
                    imgBmp.Save(sampleImg, System.Drawing.Imaging.ImageFormat.Png);
                }
                string imgPdf = FileActions.ConvertImageToPdf(sampleImg);
                if (!File.Exists(imgPdf))
                {
                    throw new Exception("Image->PDF output was not created");
                }
                byte[] pdfHdr = File.ReadAllBytes(imgPdf);
                if (pdfHdr.Length < 100 || pdfHdr[0] != 0x25 || pdfHdr[1] != 0x50)
                {
                    throw new Exception("Image->PDF output is not a valid PDF");
                }

                // Verify 1-page PDF -> Word conversion (single-process fast path)
                string samplePdf1 = Path.Combine(tempDir, "sample1.pdf");
                WriteMinimalPdf(samplePdf1, 1);
                string docx1 = FileActions.ConvertPdfToWord(samplePdf1);
                AssertValidDocx(docx1);

                // Verify 12-page PDF -> Word conversion (adaptive multi-processing path)
                string samplePdf12 = Path.Combine(tempDir, "sample12.pdf");
                WriteMinimalPdf(samplePdf12, 12);
                string docx12 = FileActions.ConvertPdfToWord(samplePdf12);
                AssertValidDocx(docx12);

                Directory.Delete(tempDir, true);

                File.WriteAllText(logPath, "SELF_TEST_OK");
                return 0;
            }
            catch (Exception ex)
            {
                File.WriteAllText(logPath, "SELF_TEST_FAIL: " + ex.ToString());
                return 1;
            }
        }

        private static void AssertValidDocx(string docxPath)
        {
            if (!File.Exists(docxPath))
            {
                throw new Exception("Converted .docx file was not created: " + docxPath);
            }
            byte[] docxBytes = File.ReadAllBytes(docxPath);
            if (docxBytes.Length < 1000 || docxBytes[0] != 0x50 || docxBytes[1] != 0x4B)
            {
                throw new Exception("Converted .docx is invalid or empty: " + docxPath);
            }
        }

        private static void WriteMinimalPdf(string path, int pageCount)
        {
            StringBuilder sb = new StringBuilder();
            sb.Append("%PDF-1.4\n");
            System.Collections.Generic.List<int> offsets = new System.Collections.Generic.List<int>();

            // 1: Catalog, 2: Pages, 3: Font
            offsets.Add(sb.Length);
            sb.Append("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

            StringBuilder kids = new StringBuilder();
            for (int i = 0; i < pageCount; i++)
            {
                kids.AppendFormat("{0} 0 R ", 4 + i * 2);
            }
            offsets.Add(sb.Length);
            sb.AppendFormat("2 0 obj\n<< /Type /Pages /Kids [{0}] /Count {1} >>\nendobj\n", kids.ToString().Trim(), pageCount);

            offsets.Add(sb.Length);
            sb.Append("3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n");

            for (int i = 0; i < pageCount; i++)
            {
                int pageObj = 4 + i * 2;
                int contentObj = pageObj + 1;

                offsets.Add(sb.Length);
                sb.AppendFormat("{0} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {1} 0 R /Resources << /Font << /F1 3 0 R >> >> >>\nendobj\n",
                    pageObj, contentObj);

                string streamData = string.Format("BT /F1 16 Tf 72 720 Td (Miyo Radial PDF Page {0}) Tj ET\n", i + 1);
                offsets.Add(sb.Length);
                sb.AppendFormat("{0} 0 obj\n<< /Length {1} >>\nstream\n{2}endstream\nendobj\n",
                    contentObj, streamData.Length, streamData);
            }

            int xrefOff = sb.Length;
            int totalObjs = 1 + offsets.Count;
            sb.AppendFormat("xref\n0 {0}\n0000000000 65535 f \n", totalObjs);
            for (int i = 0; i < offsets.Count; i++)
            {
                sb.AppendFormat("{0:D10} 00000 n \n", offsets[i]);
            }
            sb.AppendFormat("trailer\n<< /Size {0} /Root 1 0 R >>\nstartxref\n{1}\n%%EOF\n", totalObjs, xrefOff);

            File.WriteAllText(path, sb.ToString(), Encoding.ASCII);
        }
    }
}
