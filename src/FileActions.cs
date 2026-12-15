using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.IO.Compression;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace MiyoRadial
{
    public class ToastWindow : Form
    {
        private System.Windows.Forms.Timer _timer;
        private static ToastWindow _currentToast;
        private static Control _uiInvoker;

        public static void SetUiInvoker(Control invoker)
        {
            _uiInvoker = invoker;
        }

        public ToastWindow(string message) : this(message, 2000)
        {
        }

        public ToastWindow(string message, int durationMs)
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;

            int dur = durationMs > 0 ? durationMs : 2000;
            RenderAndPosition(message);

            _timer = new System.Windows.Forms.Timer();
            _timer.Interval = dur;
            _timer.Tick += delegate
            {
                _timer.Stop();
                if (_currentToast == this) _currentToast = null;
                Close();
                Dispose();
            };
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= NativeMethods.WS_EX_LAYERED |
                              NativeMethods.WS_EX_TOPMOST |
                              NativeMethods.WS_EX_TOOLWINDOW |
                              NativeMethods.WS_EX_TRANSPARENT |
                              NativeMethods.WS_EX_NOACTIVATE;
                return cp;
            }
        }

        protected override bool ShowWithoutActivation
        {
            get { return true; }
        }

        private void RenderAndPosition(string message)
        {
            Screen scr = Screen.FromPoint(Cursor.Position);
            double scale = NativeMethods.GetDpiScaleAtPoint(scr.WorkingArea.Right - 10, scr.WorkingArea.Bottom - 10);

            int maxWidth = (int)Math.Round(380 * scale);
            int padX = (int)Math.Round(15 * scale);
            int padY = (int)Math.Round(10 * scale);

            int width, height;
            using (Bitmap tmp = new Bitmap(1, 1))
            using (Graphics gMeasure = Graphics.FromImage(tmp))
            using (Font font = new Font("Segoe UI", (float)(12.5 * scale), FontStyle.Regular, GraphicsUnit.Pixel))
            {
                SizeF sz = gMeasure.MeasureString(message ?? "", font, maxWidth - padX * 2);
                width = Math.Max((int)Math.Round(120 * scale), (int)Math.Ceiling(sz.Width) + padX * 2);
                height = Math.Max((int)Math.Round(36 * scale), (int)Math.Ceiling(sz.Height) + padY * 2);
            }

            Rectangle work = scr.WorkingArea;
            int left = work.Right - width - (int)Math.Round(20 * scale);
            int top = work.Bottom - height - (int)Math.Round(20 * scale);
            Bounds = new Rectangle(left, top, width, height);

            using (Bitmap bmp = new Bitmap(width, height, PixelFormat.Format32bppPArgb))
            using (Graphics g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.Clear(Color.Transparent);

                int radius = (int)Math.Round(10 * scale);
                using (GraphicsPath path = CreateRoundedRect(new RectangleF(1, 1, width - 2, height - 2), radius))
                using (SolidBrush bg = new SolidBrush(Color.FromArgb(0xEC, 0x16, 0x1A, 0x24)))
                using (Pen border = new Pen(Color.FromArgb(0x60, 0x38, 0xBD, 0xF8), (float)(1.2 * scale)))
                {
                    g.FillPath(bg, path);
                    g.DrawPath(border, path);
                }

                using (Font font = new Font("Segoe UI", (float)(12.5 * scale), FontStyle.Regular, GraphicsUnit.Pixel))
                using (SolidBrush textBrush = new SolidBrush(Color.White))
                {
                    RectangleF textRect = new RectangleF(padX, padY, width - padX * 2, height - padY * 2);
                    g.DrawString(message ?? "", font, textBrush, textRect);
                }

                IntPtr h = Handle;
                NativeMethods.ApplyLayeredBitmap(h, bmp, left, top, 255);
            }
        }

        public void ShowToastWindow()
        {
            NativeMethods.ShowWindow(Handle, NativeMethods.SW_SHOWNOACTIVATE);
            _timer.Start();
        }

        private static GraphicsPath CreateRoundedRect(RectangleF bounds, float radius)
        {
            float d = radius * 2.0f;
            GraphicsPath path = new GraphicsPath();
            path.AddArc(bounds.X, bounds.Y, d, d, 180, 90);
            path.AddArc(bounds.Right - d, bounds.Y, d, d, 270, 90);
            path.AddArc(bounds.Right - d, bounds.Bottom - d, d, d, 0, 90);
            path.AddArc(bounds.X, bounds.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        public static void ShowToast(string message, bool enabled)
        {
            ShowToast(message, enabled, 2000);
        }

        public static void ShowToast(string message, bool enabled, int durationMs)
        {
            if (!enabled || _uiInvoker == null || _uiInvoker.IsDisposed) return;
            try
            {
                _uiInvoker.BeginInvoke(new Action(delegate
                {
                    try
                    {
                        if (_currentToast != null && !_currentToast.IsDisposed)
                        {
                            try
                            {
                                _currentToast.Close();
                                _currentToast.Dispose();
                            }
                            catch { }
                            _currentToast = null;
                        }
                        ToastWindow toast = new ToastWindow(message, durationMs);
                        _currentToast = toast;
                        toast.ShowToastWindow();
                    }
                    catch { }
                }));
            }
            catch { }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && _timer != null)
            {
                _timer.Stop();
                _timer.Dispose();
                _timer = null;
            }
            base.Dispose(disposing);
        }
    }

    public static class FileActions
    {
        private static string _cachedPythonExe = null;

        public static SliceConfig ResolveSmartRightSlice(SliceConfig defaultSlice, string targetPath, bool smartEnabled)
        {
            if (!smartEnabled || string.IsNullOrEmpty(targetPath))
            {
                return defaultSlice;
            }

            if (Directory.Exists(targetPath))
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "Terminal",
                    Icon = "\uE756",
                    Action = "open_terminal",
                    Command = "",
                    AccentColor = "#A78BFA"
                };
            }

            string ext = (Path.GetExtension(targetPath) ?? "").ToLowerInvariant();
            if (ext == ".pdf")
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "PDF \u2192 Word",
                    Icon = "\uE8A5",
                    Action = "pdf_to_word",
                    Command = "",
                    AccentColor = "#60A5FA"
                };
            }
            if (ext == ".zip")
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "Giải nén",
                    Icon = "\uE8B7",
                    Action = "extract_zip",
                    Command = "",
                    AccentColor = "#34D399"
                };
            }
            if (ext == ".png" || ext == ".jpg" || ext == ".jpeg" || ext == ".webp" || ext == ".bmp")
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "Ảnh \u2192 PDF",
                    Icon = "\uEB9F",
                    Action = "image_to_pdf",
                    Command = "",
                    AccentColor = "#F472B6"
                };
            }
            if (ext == ".txt" || ext == ".py" || ext == ".cs" || ext == ".js" || ext == ".ts" ||
                ext == ".json" || ext == ".html" || ext == ".css" || ext == ".md" ||
                ext == ".xml" || ext == ".csv" || ext == ".log")
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "VS Code",
                    Icon = "\uE943",
                    Action = "open_vscode",
                    Command = "",
                    AccentColor = "#38BDF8"
                };
            }
            if (ext == ".docx" || ext == ".doc" || ext == ".xlsx" || ext == ".xls" || ext == ".pptx" || ext == ".ppt")
            {
                return new SliceConfig
                {
                    Direction = "Right",
                    Label = "Nhân bản",
                    Icon = "\uE8C8",
                    Action = "duplicate_file",
                    Command = "",
                    AccentColor = "#FB923C"
                };
            }

            return defaultSlice;
        }

        public static void Execute(SliceConfig slice, string targetPath, bool showToasts)
        {
            if (slice == null || string.IsNullOrEmpty(targetPath)) return;

            string action = (slice.Action ?? "").Trim().ToLowerInvariant();
            string name = Path.GetFileName(targetPath);
            if (string.IsNullOrEmpty(name)) name = targetPath;

            if (action == "copy_path")
            {
                try
                {
                    Clipboard.SetText(targetPath);
                    ToastWindow.ShowToast("Đã copy đường dẫn: " + name, showToasts);
                }
                catch (Exception ex)
                {
                    ToastWindow.ShowToast("Lỗi copy: " + ex.Message, showToasts);
                }
                return;
            }

            if (action == "open_vscode")
            {
                OpenInVsCode(targetPath, showToasts);
                return;
            }

            if (action == "open_terminal")
            {
                OpenTerminal(targetPath, showToasts);
                return;
            }

            if (action == "compress_zip")
            {
                ToastWindow.ShowToast("Đang nén ZIP: " + name + "...", showToasts, 10000);
                ThreadPool.QueueUserWorkItem(delegate
                {
                    try
                    {
                        string zipPath = CreateZipArchive(targetPath);
                        ToastWindow.ShowToast("Đã nén xong: " + Path.GetFileName(zipPath), showToasts, 2600);
                    }
                    catch (Exception ex)
                    {
                        ToastWindow.ShowToast("Lỗi nén ZIP: " + ex.Message, showToasts, 3000);
                    }
                });
                return;
            }

            if (action == "properties")
            {
                ShowFileProperties(targetPath);
                return;
            }

            if (action == "pdf_to_word")
            {
                if (!File.Exists(targetPath) ||
                    !string.Equals(Path.GetExtension(targetPath), ".pdf", StringComparison.OrdinalIgnoreCase))
                {
                    ToastWindow.ShowToast("Chỉ hỗ trợ chuyển file .pdf sang Word!", showToasts, 2600);
                    return;
                }

                ToastWindow.ShowToast("Đang chuyển PDF → Word: " + name + "...", showToasts, 15000);
                ThreadPool.QueueUserWorkItem(delegate
                {
                    try
                    {
                        string docxPath = ConvertPdfToWord(targetPath);
                        ToastWindow.ShowToast("Đã chuyển xong: " + Path.GetFileName(docxPath), showToasts, 3200);
                    }
                    catch (Exception ex)
                    {
                        Program.Log("ConvertPdfToWord error: " + ex.ToString());
                        ToastWindow.ShowToast("Lỗi chuyển PDF → Word: " + ex.Message, showToasts, 3500);
                    }
                });
                return;
            }

            if (action == "extract_zip")
            {
                ToastWindow.ShowToast("Đang giải nén: " + name + "...", showToasts, 10000);
                ThreadPool.QueueUserWorkItem(delegate
                {
                    try
                    {
                        string outDir = ExtractZipArchive(targetPath);
                        ToastWindow.ShowToast("Đã giải nén vào: " + Path.GetFileName(outDir), showToasts, 3000);
                    }
                    catch (Exception ex)
                    {
                        Program.Log("ExtractZipArchive error: " + ex.ToString());
                        ToastWindow.ShowToast("Lỗi giải nén: " + ex.Message, showToasts, 3200);
                    }
                });
                return;
            }

            if (action == "image_to_pdf")
            {
                ToastWindow.ShowToast("Đang chuyển Ảnh → PDF: " + name + "...", showToasts, 10000);
                ThreadPool.QueueUserWorkItem(delegate
                {
                    try
                    {
                        string pdfOut = ConvertImageToPdf(targetPath);
                        ToastWindow.ShowToast("Đã tạo PDF: " + Path.GetFileName(pdfOut), showToasts, 3000);
                    }
                    catch (Exception ex)
                    {
                        Program.Log("ConvertImageToPdf error: " + ex.ToString());
                        ToastWindow.ShowToast("Lỗi chuyển Ảnh → PDF: " + ex.Message, showToasts, 3200);
                    }
                });
                return;
            }

            if (action == "duplicate_file")
            {
                ThreadPool.QueueUserWorkItem(delegate
                {
                    try
                    {
                        string copyPath = DuplicateFile(targetPath);
                        ToastWindow.ShowToast("Đã nhân bản: " + Path.GetFileName(copyPath), showToasts, 2600);
                    }
                    catch (Exception ex)
                    {
                        Program.Log("DuplicateFile error: " + ex.ToString());
                        ToastWindow.ShowToast("Lỗi nhân bản: " + ex.Message, showToasts, 3000);
                    }
                });
                return;
            }

            if (action == "custom_command" && !string.IsNullOrEmpty(slice.Command))
            {
                RunCustomCommand(slice.Command, targetPath, showToasts);
            }
        }

        private static string ResolvePythonExe()
        {
            if (!string.IsNullOrEmpty(_cachedPythonExe) && File.Exists(_cachedPythonExe))
            {
                return _cachedPythonExe;
            }

            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string[] candidates = new string[]
            {
                Path.Combine(localApp, @"Python\pythoncore-3.14-64\python.exe"),
                Path.Combine(localApp, @"Programs\Python\Python314\python.exe"),
                Path.Combine(localApp, @"Programs\Python\Python313\python.exe"),
                Path.Combine(localApp, @"Programs\Python\Python312\python.exe")
            };

            for (int i = 0; i < candidates.Length; i++)
            {
                if (File.Exists(candidates[i]))
                {
                    _cachedPythonExe = candidates[i];
                    return _cachedPythonExe;
                }
            }

            try
            {
                ProcessStartInfo probe = new ProcessStartInfo("py.exe", "-c \"import sys; print(sys.executable)\"");
                probe.UseShellExecute = false;
                probe.CreateNoWindow = true;
                probe.RedirectStandardOutput = true;
                using (Process p = Process.Start(probe))
                {
                    if (p != null)
                    {
                        string line = (p.StandardOutput.ReadToEnd() ?? "").Trim();
                        p.WaitForExit(3000);
                        if (!string.IsNullOrEmpty(line) && File.Exists(line))
                        {
                            _cachedPythonExe = line;
                            return _cachedPythonExe;
                        }
                    }
                }
            }
            catch { }

            return "py.exe";
        }

        public static string ConvertPdfToWord(string pdfPath)
        {
            if (!File.Exists(pdfPath))
            {
                throw new FileNotFoundException("Không tìm thấy file PDF.", pdfPath);
            }

            string dir = Path.GetDirectoryName(pdfPath);
            if (string.IsNullOrEmpty(dir)) dir = Path.GetPathRoot(pdfPath);
            string baseName = Path.GetFileNameWithoutExtension(pdfPath);
            if (string.IsNullOrEmpty(baseName)) baseName = "converted";

            string outDocx = Path.Combine(dir, baseName + ".docx");
            int idx = 2;
            while (File.Exists(outDocx))
            {
                outDocx = Path.Combine(dir, string.Format("{0} ({1}).docx", baseName, idx));
                idx++;
            }

            string scriptPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "scripts", "pdf_to_word.py");
            if (!File.Exists(scriptPath))
            {
                throw new FileNotFoundException("Không tìm thấy script chuyển PDF sang Word.", scriptPath);
            }

            string pythonExe = ResolvePythonExe();

            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = pythonExe;
            psi.Arguments = string.Format("-O -W ignore \"{0}\" \"{1}\" \"{2}\"", scriptPath, pdfPath, outDocx);
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;
            psi.EnvironmentVariables["PYTHONIOENCODING"] = "utf-8";

            using (Process proc = Process.Start(psi))
            {
                if (proc == null)
                {
                    throw new Exception("Không thể khởi chạy Python.");
                }

                string stderr = "";
                Thread errThread = new Thread(delegate()
                {
                    try { stderr = proc.StandardError.ReadToEnd(); } catch { }
                });
                errThread.IsBackground = true;
                errThread.Start();

                try { proc.StandardOutput.ReadToEnd(); } catch { }

                if (!proc.WaitForExit(180000))
                {
                    try { proc.Kill(); } catch { }
                    throw new TimeoutException("Quá thời gian chuyển đổi PDF → Word.");
                }
                errThread.Join(2000);

                if (proc.ExitCode != 0 || !File.Exists(outDocx))
                {
                    string errMsg = (stderr ?? "").Trim();
                    if (errMsg.Length > 220) errMsg = errMsg.Substring(errMsg.Length - 220);
                    throw new Exception(string.IsNullOrEmpty(errMsg) ? "Chuyển PDF thất bại." : errMsg);
                }
            }

            return outDocx;
        }

        public static string ExtractZipArchive(string zipPath)
        {
            if (!File.Exists(zipPath))
            {
                throw new FileNotFoundException("Không tìm thấy file ZIP.", zipPath);
            }
            string parent = Path.GetDirectoryName(zipPath);
            if (string.IsNullOrEmpty(parent)) parent = Path.GetPathRoot(zipPath);
            string baseName = Path.GetFileNameWithoutExtension(zipPath);
            if (string.IsNullOrEmpty(baseName)) baseName = "extracted";

            string outDir = Path.Combine(parent, baseName);
            int idx = 2;
            while (Directory.Exists(outDir))
            {
                outDir = Path.Combine(parent, string.Format("{0} ({1})", baseName, idx));
                idx++;
            }

            ZipFile.ExtractToDirectory(zipPath, outDir);
            return outDir;
        }

        public static string ConvertImageToPdf(string imagePath)
        {
            if (!File.Exists(imagePath))
            {
                throw new FileNotFoundException("Không tìm thấy file ảnh.", imagePath);
            }

            string dir = Path.GetDirectoryName(imagePath);
            if (string.IsNullOrEmpty(dir)) dir = Path.GetPathRoot(imagePath);
            string baseName = Path.GetFileNameWithoutExtension(imagePath);
            if (string.IsNullOrEmpty(baseName)) baseName = "image";

            string outPdf = Path.Combine(dir, baseName + ".pdf");
            int idx = 2;
            while (File.Exists(outPdf))
            {
                outPdf = Path.Combine(dir, string.Format("{0} ({1}).pdf", baseName, idx));
                idx++;
            }

            string scriptPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "scripts", "image_to_pdf.py");
            if (!File.Exists(scriptPath))
            {
                throw new FileNotFoundException("Không tìm thấy script chuyển ảnh sang PDF.", scriptPath);
            }

            string pythonExe = ResolvePythonExe();
            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = pythonExe;
            psi.Arguments = string.Format("-O -W ignore \"{0}\" \"{1}\" \"{2}\"", scriptPath, imagePath, outPdf);
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;
            psi.EnvironmentVariables["PYTHONIOENCODING"] = "utf-8";

            using (Process proc = Process.Start(psi))
            {
                if (proc == null)
                {
                    throw new Exception("Không thể khởi chạy Python.");
                }
                string stderr = "";
                Thread errThread = new Thread(delegate()
                {
                    try { stderr = proc.StandardError.ReadToEnd(); } catch { }
                });
                errThread.IsBackground = true;
                errThread.Start();
                try { proc.StandardOutput.ReadToEnd(); } catch { }

                if (!proc.WaitForExit(60000))
                {
                    try { proc.Kill(); } catch { }
                    throw new TimeoutException("Quá thời gian chuyển Ảnh → PDF.");
                }
                errThread.Join(2000);

                if (proc.ExitCode != 0 || !File.Exists(outPdf))
                {
                    string errMsg = (stderr ?? "").Trim();
                    if (errMsg.Length > 200) errMsg = errMsg.Substring(errMsg.Length - 200);
                    throw new Exception(string.IsNullOrEmpty(errMsg) ? "Chuyển ảnh thất bại." : errMsg);
                }
            }
            return outPdf;
        }

        public static string DuplicateFile(string srcPath)
        {
            if (!File.Exists(srcPath))
            {
                throw new FileNotFoundException("Không tìm thấy file.", srcPath);
            }
            string dir = Path.GetDirectoryName(srcPath);
            if (string.IsNullOrEmpty(dir)) dir = Path.GetPathRoot(srcPath);
            string baseName = Path.GetFileNameWithoutExtension(srcPath);
            string ext = Path.GetExtension(srcPath);

            string dest = Path.Combine(dir, baseName + " - Copy" + ext);
            int idx = 2;
            while (File.Exists(dest))
            {
                dest = Path.Combine(dir, string.Format("{0} - Copy ({1}){2}", baseName, idx, ext));
                idx++;
            }

            File.Copy(srcPath, dest, false);
            return dest;
        }

        public static string CreateZipArchive(string targetPath)
        {
            bool isDir = Directory.Exists(targetPath);
            bool isFile = File.Exists(targetPath);
            if (!isDir && !isFile)
            {
                throw new FileNotFoundException("Không tìm thấy file hoặc thư mục.", targetPath);
            }

            string parent = Path.GetDirectoryName(targetPath);
            if (string.IsNullOrEmpty(parent)) parent = Path.GetPathRoot(targetPath);

            string baseName = isDir
                ? Path.GetFileName(targetPath.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar))
                : Path.GetFileNameWithoutExtension(targetPath);
            if (string.IsNullOrEmpty(baseName)) baseName = "archive";

            string zipPath = Path.Combine(parent, baseName + ".zip");
            int idx = 2;
            while (File.Exists(zipPath))
            {
                zipPath = Path.Combine(parent, string.Format("{0} ({1}).zip", baseName, idx));
                idx++;
            }

            if (isDir)
            {
                ZipFile.CreateFromDirectory(targetPath, zipPath, CompressionLevel.Optimal, true);
            }
            else
            {
                using (ZipArchive archive = ZipFile.Open(zipPath, ZipArchiveMode.Create))
                {
                    archive.CreateEntryFromFile(targetPath, Path.GetFileName(targetPath), CompressionLevel.Optimal);
                }
            }
            return zipPath;
        }

        private static void OpenInVsCode(string targetPath, bool showToasts)
        {
            string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string codeExe = Path.Combine(localAppData, @"Programs\Microsoft VS Code\Code.exe");
            string progFiles = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
            string codeExeGlobal = Path.Combine(progFiles, @"Microsoft VS Code\Code.exe");

            try
            {
                if (File.Exists(codeExe))
                {
                    Process.Start(new ProcessStartInfo(codeExe, "\"" + targetPath + "\"") { UseShellExecute = false });
                    ToastWindow.ShowToast("Đang mở bằng VS Code...", showToasts);
                    return;
                }
                if (File.Exists(codeExeGlobal))
                {
                    Process.Start(new ProcessStartInfo(codeExeGlobal, "\"" + targetPath + "\"") { UseShellExecute = false });
                    ToastWindow.ShowToast("Đang mở bằng VS Code...", showToasts);
                    return;
                }

                ProcessStartInfo psi = new ProcessStartInfo("cmd.exe", "/c code \"" + targetPath + "\"");
                psi.UseShellExecute = false;
                psi.CreateNoWindow = true;
                Process.Start(psi);
                ToastWindow.ShowToast("Đang mở bằng VS Code...", showToasts);
            }
            catch
            {
                OpenTerminal(targetPath, showToasts);
            }
        }

        private static void OpenTerminal(string targetPath, bool showToasts)
        {
            string dir = Directory.Exists(targetPath) ? targetPath : Path.GetDirectoryName(targetPath);
            if (string.IsNullOrEmpty(dir)) dir = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);

            try
            {
                Process.Start(new ProcessStartInfo("wt.exe", "-d \"" + dir + "\"") { UseShellExecute = true });
                ToastWindow.ShowToast("Đã mở Windows Terminal", showToasts);
            }
            catch
            {
                try
                {
                    ProcessStartInfo psi = new ProcessStartInfo("powershell.exe");
                    psi.WorkingDirectory = dir;
                    psi.UseShellExecute = true;
                    Process.Start(psi);
                    ToastWindow.ShowToast("Đã mở PowerShell", showToasts);
                }
                catch { }
            }
        }

        private static void ShowFileProperties(string targetPath)
        {
            NativeMethods.SHELLEXECUTEINFO info = new NativeMethods.SHELLEXECUTEINFO();
            info.cbSize = Marshal.SizeOf(info);
            info.lpVerb = "properties";
            info.lpFile = targetPath;
            info.nShow = NativeMethods.SW_SHOW;
            info.fMask = NativeMethods.SEE_MASK_INVOKEIDLIST;
            NativeMethods.ShellExecuteEx(ref info);
        }

        private static void RunCustomCommand(string commandTemplate, string targetPath, bool showToasts)
        {
            try
            {
                string dir = Directory.Exists(targetPath) ? targetPath : Path.GetDirectoryName(targetPath);
                string name = Path.GetFileName(targetPath);
                string cmd = commandTemplate
                    .Replace("{path}", targetPath)
                    .Replace("{dir}", dir ?? "")
                    .Replace("{name}", name ?? "");

                ProcessStartInfo psi = new ProcessStartInfo("cmd.exe", "/c " + cmd);
                psi.UseShellExecute = false;
                psi.CreateNoWindow = true;
                Process.Start(psi);
                ToastWindow.ShowToast("Đã chạy lệnh tùy chỉnh", showToasts);
            }
            catch (Exception ex)
            {
                ToastWindow.ShowToast("Lỗi lệnh: " + ex.Message, showToasts);
            }
        }
    }
}
