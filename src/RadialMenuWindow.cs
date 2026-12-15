using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace MiyoRadial
{
    public class RadialMenuWindow : Form
    {
        private const double BaseSize = 350.0;
        private const double BaseCenter = 175.0;
        private const double BaseCenterRadius = 41.0;
        private const double BaseInnerRadius = 55.0;
        private const double BaseOuterRadius = 134.0;
        private const double BaseHoverPop = 9.0;

        private class SliceSlot
        {
            public SliceConfig Config;
            public string Direction;
            public double StartDeg;
            public double EndDeg;
            public double MidDeg;
            public Color Accent;
        }

        private class ThemePalette
        {
            public Color SliceBg;
            public Color CenterBg;
            public Color DefaultStroke;
            public Color TitleText;
            public Color SubText;
            public Color RadarColor;
            public Color[] Accents;
            public bool IsLight;
        }

        private AppConfig _config;
        private string _targetPath;
        private string _fileSizeBadge = "";
        private bool _targetIsPdf;
        private List<SliceSlot> _slots = new List<SliceSlot>();
        private int _hoveredIndex = -1;
        private bool _centerHovered = false;
        private DateTime _shownAt = DateTime.MinValue;

        private Bitmap _backBuffer;
        private int _bufferSize = 0;
        private double _currentScale = 1.0;
        private int _currentLeft = 0;
        private int _currentTop = 0;

        // 60fps on-demand animation state (timer stops completely when settled)
        private System.Windows.Forms.Timer _animTimer;
        private float _openProgress = 1.0f;
        private float[] _popProgress = new float[4];
        private bool _pointerVisible = false;
        private float _pointerAngleDeg = -90.0f;
        private float _targetAngleDeg = -90.0f;

        public event Action<SliceConfig, string> ActionSelected;

        public RadialMenuWindow(AppConfig config)
        {
            _config = config;

            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Size = new Size(350, 350);

            _animTimer = new System.Windows.Forms.Timer();
            _animTimer.Interval = 16;
            _animTimer.Tick += OnAnimTick;

            RebuildSlots();

            // Force handle creation so GetWindowHandle() is valid even before first Show()
            IntPtr dummy = Handle;
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= NativeMethods.WS_EX_LAYERED | NativeMethods.WS_EX_TOPMOST | NativeMethods.WS_EX_TOOLWINDOW;
                return cp;
            }
        }

        public IntPtr GetWindowHandle()
        {
            return IsDisposed ? IntPtr.Zero : Handle;
        }

        public void UpdateConfig(AppConfig config)
        {
            _config = config;
            RebuildSlots();
            if (Visible)
            {
                RenderAndPresent();
            }
        }

        private ThemePalette GetThemePalette()
        {
            string name = (_config != null && !string.IsNullOrEmpty(_config.Theme)) ? _config.Theme : "CyberNeon";
            if (string.Equals(name, "SakuraGlow", StringComparison.OrdinalIgnoreCase))
            {
                return new ThemePalette
                {
                    SliceBg = Color.FromArgb(236, 0x24, 0x16, 0x28),
                    CenterBg = Color.FromArgb(242, 0x1C, 0x10, 0x20),
                    DefaultStroke = Color.FromArgb(80, 0xF9, 0xA8, 0xD4),
                    TitleText = Color.FromArgb(0xFF, 0xF1, 0xF7),
                    SubText = Color.FromArgb(0xF9, 0xA8, 0xD4),
                    RadarColor = Color.FromArgb(0xF4, 0x72, 0xB6),
                    Accents = new Color[]
                    {
                        Color.FromArgb(0xF4, 0x72, 0xB6),
                        Color.FromArgb(0xC0, 0x84, 0xFC),
                        Color.FromArgb(0xFB, 0x71, 0x85),
                        Color.FromArgb(0x5E, 0xEA, 0xD4)
                    },
                    IsLight = false
                };
            }
            if (string.Equals(name, "MatrixHacker", StringComparison.OrdinalIgnoreCase))
            {
                return new ThemePalette
                {
                    SliceBg = Color.FromArgb(238, 0x0C, 0x17, 0x10),
                    CenterBg = Color.FromArgb(244, 0x08, 0x11, 0x0B),
                    DefaultStroke = Color.FromArgb(85, 0x22, 0xC5, 0x5E),
                    TitleText = Color.FromArgb(0xDC, 0xFC, 0xE7),
                    SubText = Color.FromArgb(0x4A, 0xDE, 0x80),
                    RadarColor = Color.FromArgb(0x22, 0xC5, 0x5E),
                    Accents = new Color[]
                    {
                        Color.FromArgb(0x22, 0xC5, 0x5E),
                        Color.FromArgb(0x4A, 0xDE, 0x80),
                        Color.FromArgb(0x10, 0xB9, 0x81),
                        Color.FromArgb(0xA3, 0xE6, 0x35)
                    },
                    IsLight = false
                };
            }
            if (string.Equals(name, "FrostedLight", StringComparison.OrdinalIgnoreCase))
            {
                return new ThemePalette
                {
                    SliceBg = Color.FromArgb(242, 0xF4, 0xF7, 0xFB),
                    CenterBg = Color.FromArgb(248, 0xFF, 0xFF, 0xFF),
                    DefaultStroke = Color.FromArgb(95, 0x94, 0xA3, 0xB8),
                    TitleText = Color.FromArgb(0x0F, 0x17, 0x2A),
                    SubText = Color.FromArgb(0x47, 0x55, 0x69),
                    RadarColor = Color.FromArgb(0x02, 0x84, 0xC7),
                    Accents = new Color[]
                    {
                        Color.FromArgb(0x02, 0x84, 0xC7),
                        Color.FromArgb(0x4F, 0x46, 0xE5),
                        Color.FromArgb(0x05, 0x96, 0x69),
                        Color.FromArgb(0xD9, 0x77, 0x06)
                    },
                    IsLight = true
                };
            }

            // Default: CyberNeon
            return new ThemePalette
            {
                SliceBg = Color.FromArgb(236, 0x1B, 0x1F, 0x2B),
                CenterBg = Color.FromArgb(242, 0x16, 0x19, 0x22),
                DefaultStroke = Color.FromArgb(72, 0xFF, 0xFF, 0xFF),
                TitleText = Color.White,
                SubText = Color.FromArgb(0xB8, 0xCB, 0xD5, 0xE1),
                RadarColor = Color.FromArgb(0x38, 0xBD, 0xF8),
                Accents = new Color[]
                {
                    Color.FromArgb(0x38, 0xBD, 0xF8),
                    Color.FromArgb(0x60, 0xA5, 0xFA),
                    Color.FromArgb(0x34, 0xD3, 0x99),
                    Color.FromArgb(0xFB, 0xBF, 0x24)
                },
                IsLight = false
            };
        }

        private void RebuildSlots()
        {
            _slots.Clear();
            ThemePalette theme = GetThemePalette();
            AddSlot("Top", -127.0, -53.0, -90.0, 0, theme);
            AddSlot("Right", -37.0, 37.0, 0.0, 1, theme);
            AddSlot("Bottom", 53.0, 127.0, 90.0, 2, theme);
            AddSlot("Left", 143.0, 217.0, 180.0, 3, theme);
        }

        private void AddSlot(string direction, double startDeg, double endDeg, double midDeg, int index, ThemePalette theme)
        {
            SliceConfig cfg = FindSliceConfig(direction);
            if (string.Equals(direction, "Right", StringComparison.OrdinalIgnoreCase))
            {
                bool smart = _config == null || _config.SmartContextSlice;
                cfg = FileActions.ResolveSmartRightSlice(cfg, _targetPath, smart);
            }

            Color fallback = theme.Accents[index % theme.Accents.Length];
            Color accent = (_config != null && !string.Equals(_config.Theme, "CyberNeon", StringComparison.OrdinalIgnoreCase))
                ? fallback
                : ParseColor(cfg.AccentColor, fallback);

            _slots.Add(new SliceSlot
            {
                Config = cfg,
                Direction = direction,
                StartDeg = startDeg,
                EndDeg = endDeg,
                MidDeg = midDeg,
                Accent = accent
            });
        }

        private SliceConfig FindSliceConfig(string direction)
        {
            if (_config != null && _config.Slices != null)
            {
                for (int i = 0; i < _config.Slices.Count; i++)
                {
                    if (string.Equals(_config.Slices[i].Direction, direction, StringComparison.OrdinalIgnoreCase))
                    {
                        return _config.Slices[i];
                    }
                }
            }
            return new SliceConfig
            {
                Direction = direction,
                Label = direction,
                Icon = "\uE946",
                Action = "properties",
                AccentColor = "#38BDF8"
            };
        }

        public void ShowAt(int physX, int physY, string targetPath)
        {
            _targetPath = targetPath;
            _targetIsPdf = !string.IsNullOrEmpty(targetPath) &&
                           string.Equals(Path.GetExtension(targetPath), ".pdf", StringComparison.OrdinalIgnoreCase);
            _fileSizeBadge = FormatFileBadge(targetPath);
            _shownAt = DateTime.UtcNow;
            _hoveredIndex = -1;
            _centerHovered = false;
            _pointerVisible = false;

            _openProgress = 0.0f;
            for (int i = 0; i < 4; i++) _popProgress[i] = 0.0f;

            RebuildSlots();

            _currentScale = NativeMethods.GetDpiScaleAtPoint(physX, physY);
            int pxSize = (int)Math.Round(BaseSize * _currentScale);

            int left = physX - (pxSize / 2);
            int top = physY - (pxSize / 2);

            NativeMethods.POINT pt = new NativeMethods.POINT { X = physX, Y = physY };
            IntPtr hMon = NativeMethods.MonitorFromPoint(pt, NativeMethods.MONITOR_DEFAULTTONEAREST);
            if (hMon != IntPtr.Zero)
            {
                NativeMethods.MONITORINFO mi = new NativeMethods.MONITORINFO();
                mi.cbSize = Marshal.SizeOf(typeof(NativeMethods.MONITORINFO));
                if (NativeMethods.GetMonitorInfo(hMon, ref mi))
                {
                    int minX = mi.rcWork.Left;
                    int minY = mi.rcWork.Top;
                    int maxX = mi.rcWork.Right - pxSize;
                    int maxY = mi.rcWork.Bottom - pxSize;

                    if (left < minX) left = minX;
                    if (top < minY) top = minY;
                    if (left > maxX) left = maxX;
                    if (top > maxY) top = maxY;
                }
            }

            _currentLeft = left;
            _currentTop = top;
            Bounds = new Rectangle(left, top, pxSize, pxSize);

            RenderAndPresent();

            if (!Visible)
            {
                Show();
            }
            Activate();
            NativeMethods.SetForegroundWindow(Handle);

            SoundFx.PlayOpen(_config == null || _config.EnableSounds);
            StartAnimIfNeeded();
        }

        public void HideMenu()
        {
            _animTimer.Stop();
            if (Visible)
            {
                Hide();
            }
            _hoveredIndex = -1;
            _centerHovered = false;
            _pointerVisible = false;
        }

        public void HandleExternalRelease(int physX, int physY)
        {
            if (!Visible) return;
            if ((DateTime.UtcNow - _shownAt).TotalMilliseconds < 220)
            {
                return;
            }

            int localX = physX - _currentLeft;
            int localY = physY - _currentTop;
            UpdateHoverFromPoint(localX, localY);

            if (_hoveredIndex >= 0 && _hoveredIndex < _slots.Count)
            {
                ExecuteHoveredSlice();
            }
            else if (_centerHovered)
            {
                HideMenu();
            }
        }

        private void StartAnimIfNeeded()
        {
            if (!_animTimer.Enabled)
            {
                _animTimer.Start();
            }
        }

        private void OnAnimTick(object sender, EventArgs e)
        {
            if (!Visible)
            {
                _animTimer.Stop();
                return;
            }

            bool dirty = false;

            if (_openProgress < 1.0f)
            {
                _openProgress = Math.Min(1.0f, _openProgress + 0.14f);
                dirty = true;
            }

            for (int i = 0; i < 4; i++)
            {
                float target = (i == _hoveredIndex) ? 1.0f : 0.0f;
                float diff = target - _popProgress[i];
                if (Math.Abs(diff) > 0.015f)
                {
                    _popProgress[i] += diff * 0.34f;
                    dirty = true;
                }
                else if (_popProgress[i] != target)
                {
                    _popProgress[i] = target;
                    dirty = true;
                }
            }

            if (_pointerVisible)
            {
                float angleDiff = NormalizeAngleDelta(_targetAngleDeg - _pointerAngleDeg);
                if (Math.Abs(angleDiff) > 0.8f)
                {
                    _pointerAngleDeg += angleDiff * 0.35f;
                    dirty = true;
                }
                else if (_pointerAngleDeg != _targetAngleDeg)
                {
                    _pointerAngleDeg = _targetAngleDeg;
                    dirty = true;
                }
            }

            if (dirty)
            {
                RenderAndPresent();
            }
            else
            {
                _animTimer.Stop();
            }
        }

        private static float NormalizeAngleDelta(float delta)
        {
            while (delta > 180.0f) delta -= 360.0f;
            while (delta < -180.0f) delta += 360.0f;
            return delta;
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == NativeMethods.WM_SYSKEYDOWN || m.Msg == NativeMethods.WM_SYSKEYUP)
            {
                int vk = m.WParam.ToInt32();
                if (vk == NativeMethods.VK_MENU)
                {
                    m.Result = IntPtr.Zero;
                    return;
                }
            }
            base.WndProc(ref m);
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            if (e.KeyCode == Keys.Escape)
            {
                e.Handled = true;
                HideMenu();
                return;
            }
            base.OnKeyDown(e);
        }

        protected override void OnDeactivate(EventArgs e)
        {
            base.OnDeactivate(e);
            if ((DateTime.UtcNow - _shownAt).TotalMilliseconds < 300) return;
            HideMenu();
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            UpdateHoverFromPoint(e.X, e.Y);
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (e.Button == MouseButtons.Right)
            {
                HideMenu();
                return;
            }
            if (e.Button == MouseButtons.Left)
            {
                UpdateHoverFromPoint(e.X, e.Y);
                if (_hoveredIndex >= 0 && _hoveredIndex < _slots.Count)
                {
                    ExecuteHoveredSlice();
                }
                else
                {
                    HideMenu();
                }
            }
        }

        private void ExecuteHoveredSlice()
        {
            if (_hoveredIndex < 0 || _hoveredIndex >= _slots.Count) return;
            SliceConfig chosen = _slots[_hoveredIndex].Config;
            string path = _targetPath;
            SoundFx.PlaySelect(_config == null || _config.EnableSounds);
            HideMenu();
            if (chosen != null && ActionSelected != null)
            {
                ActionSelected(chosen, path);
            }
        }

        private void UpdateHoverFromPoint(int localX, int localY)
        {
            double s = _currentScale;
            double cx = BaseCenter * s;
            double cy = BaseCenter * s;
            double dx = localX - cx;
            double dy = localY - cy;
            double dist = Math.Sqrt(dx * dx + dy * dy);

            float angle = (float)(Math.Atan2(dy, dx) * 180.0 / Math.PI);
            if (dist > 8.0 * s)
            {
                if (!_pointerVisible)
                {
                    _pointerVisible = true;
                    _pointerAngleDeg = angle;
                }
                _targetAngleDeg = angle;
            }

            int newHovered = -1;
            bool newCenterHovered = false;

            if (dist <= BaseCenterRadius * s)
            {
                newCenterHovered = true;
            }
            else if (dist >= (BaseInnerRadius - 6.0) * s && dist <= (BaseOuterRadius + 20.0) * s)
            {
                for (int i = 0; i < _slots.Count; i++)
                {
                    if (IsAngleInRange(angle, _slots[i].StartDeg, _slots[i].EndDeg))
                    {
                        newHovered = i;
                        break;
                    }
                }
            }

            if (newHovered != _hoveredIndex)
            {
                if (newHovered >= 0)
                {
                    SoundFx.PlayHover(_config == null || _config.EnableSounds);
                }
                _hoveredIndex = newHovered;
                _centerHovered = newCenterHovered;
                StartAnimIfNeeded();
                RenderAndPresent();
            }
            else if (newCenterHovered != _centerHovered)
            {
                _centerHovered = newCenterHovered;
                RenderAndPresent();
            }
            else if (_pointerVisible && Math.Abs(NormalizeAngleDelta(_targetAngleDeg - _pointerAngleDeg)) > 1.0f)
            {
                StartAnimIfNeeded();
            }
        }

        private static bool IsAngleInRange(double deg, double startDeg, double endDeg)
        {
            double norm = deg;
            while (norm < startDeg) norm += 360.0;
            while (norm >= startDeg + 360.0) norm -= 360.0;
            return norm <= endDeg;
        }

        public void RenderAndPresent()
        {
            double s = _currentScale;
            int pxSize = (int)Math.Round(BaseSize * s);
            if (_backBuffer == null || _bufferSize != pxSize)
            {
                if (_backBuffer != null) _backBuffer.Dispose();
                _backBuffer = new Bitmap(pxSize, pxSize, PixelFormat.Format32bppPArgb);
                _bufferSize = pxSize;
            }

            ThemePalette theme = GetThemePalette();

            // Spring overshoot entrance curve: 0.72 -> 1.03 -> 1.0
            double t = _openProgress;
            double spring = (t >= 1.0)
                ? 1.0
                : 1.0 - Math.Pow(1.0 - t, 3.0) + Math.Sin(t * Math.PI) * 0.045;
            double animScale = 0.72 + 0.28 * spring;
            double es = s * animScale;
            byte masterAlpha = (byte)Math.Min(255, Math.Max(0, (int)(255.0 * Math.Min(1.0, t * 1.4))));

            using (Graphics g = Graphics.FromImage(_backBuffer))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.CompositingQuality = CompositingQuality.HighQuality;
                g.Clear(Color.Transparent);

                double cx = BaseCenter * s;
                double cy = BaseCenter * s;
                double rIn = BaseInnerRadius * es;
                double rOut = BaseOuterRadius * es;
                double rCenter = BaseCenterRadius * es;

                for (int i = 0; i < _slots.Count; i++)
                {
                    SliceSlot slot = _slots[i];
                    float popT = (i < 4) ? _popProgress[i] : 0.0f;
                    bool isHovered = (i == _hoveredIndex);
                    bool isPdfAction = string.Equals(slot.Config.Action, "pdf_to_word", StringComparison.OrdinalIgnoreCase);
                    double alphaMul = (isPdfAction && !_targetIsPdf) ? 0.52 : 1.0;

                    double popDist = BaseHoverPop * es * popT;
                    double midRad = slot.MidDeg * Math.PI / 180.0;
                    double scx = cx + popDist * Math.Cos(midRad);
                    double scy = cy + popDist * Math.Sin(midRad);

                    using (GraphicsPath path = BuildWedgePath(scx, scy, rIn, rOut, slot.StartDeg, slot.EndDeg))
                    {
                        // Soft shadow pass
                        using (GraphicsPath shadowPath = BuildWedgePath(scx, scy + 2.5 * es, rIn, rOut + 1.5 * es, slot.StartDeg, slot.EndDeg))
                        using (SolidBrush shadowBrush = new SolidBrush(Color.FromArgb((int)((theme.IsLight ? 36 : 60) * alphaMul), 0, 0, 0)))
                        {
                            g.FillPath(shadowBrush, shadowPath);
                        }

                        // Neon outer glow when hovering
                        if (popT > 0.05f)
                        {
                            using (Pen glowPen = new Pen(Color.FromArgb((int)(65 * popT * alphaMul), slot.Accent.R, slot.Accent.G, slot.Accent.B), (float)(5.5 * es)))
                            {
                                glowPen.LineJoin = LineJoin.Round;
                                g.DrawPath(glowPen, path);
                            }
                        }

                        Color baseBg = theme.SliceBg;
                        Color fillColor;
                        if (popT > 0.01f)
                        {
                            int r = theme.IsLight
                                ? Math.Max(0, baseBg.R - (int)(18 * popT))
                                : Math.Min(255, baseBg.R + (int)((slot.Accent.R / 4.5) * popT));
                            int gr = theme.IsLight
                                ? Math.Max(0, baseBg.G - (int)(12 * popT))
                                : Math.Min(255, baseBg.G + (int)((slot.Accent.G / 4.5) * popT));
                            int b = theme.IsLight
                                ? Math.Max(0, baseBg.B - (int)(6 * popT))
                                : Math.Min(255, baseBg.B + (int)((slot.Accent.B / 4.5) * popT));
                            fillColor = Color.FromArgb((int)(Math.Min(248, baseBg.A + 10 * popT) * alphaMul), r, gr, b);
                        }
                        else
                        {
                            fillColor = Color.FromArgb((int)(baseBg.A * alphaMul), baseBg.R, baseBg.G, baseBg.B);
                        }

                        using (SolidBrush fillBrush = new SolidBrush(fillColor))
                        {
                            g.FillPath(fillBrush, path);
                        }

                        Color strokeColor = isHovered
                            ? Color.FromArgb((int)(255 * alphaMul), slot.Accent.R, slot.Accent.G, slot.Accent.B)
                            : Color.FromArgb((int)(theme.DefaultStroke.A * alphaMul), theme.DefaultStroke.R, theme.DefaultStroke.G, theme.DefaultStroke.B);
                        float strokeW = (float)((1.4 + 0.7 * popT) * es);

                        using (Pen strokePen = new Pen(strokeColor, strokeW))
                        {
                            g.DrawPath(strokePen, path);
                        }
                    }

                    // Icon + Label at midpoint
                    double midR = (rIn + rOut) / 2.0;
                    float lx = (float)(scx + midR * Math.Cos(midRad));
                    float ly = (float)(scy + midR * Math.Sin(midRad));

                    string iconText = string.IsNullOrEmpty(slot.Config.Icon) ? "\uE946" : slot.Config.Icon;
                    string labelText = slot.Config.Label ?? slot.Direction;

                    using (Font iconFont = new Font("Segoe MDL2 Assets", (float)(16.5 * es), FontStyle.Regular, GraphicsUnit.Pixel))
                    using (Font labelFont = new Font("Segoe UI", (float)(11.5 * es), FontStyle.Bold, GraphicsUnit.Pixel))
                    using (SolidBrush iconBrush = new SolidBrush(Color.FromArgb((int)(255 * alphaMul), slot.Accent.R, slot.Accent.G, slot.Accent.B)))
                    using (SolidBrush labelBrush = new SolidBrush(Color.FromArgb((int)(255 * alphaMul), theme.TitleText.R, theme.TitleText.G, theme.TitleText.B)))
                    using (StringFormat sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                    {
                        g.DrawString(iconText, iconFont, iconBrush, lx, ly - (float)(9.0 * es), sf);
                        g.DrawString(labelText, labelFont, labelBrush, lx, ly + (float)(11.0 * es), sf);
                    }
                }

                // Draw center circle shadow
                using (SolidBrush cShadow = new SolidBrush(Color.FromArgb(theme.IsLight ? 45 : 80, 0, 0, 0)))
                {
                    g.FillEllipse(cShadow,
                        (float)(cx - rCenter - 1 * es),
                        (float)(cy - rCenter + 2 * es),
                        (float)(rCenter * 2 + 2 * es),
                        (float)(rCenter * 2 + 2 * es));
                }

                // Draw center circle
                using (SolidBrush cFill = new SolidBrush(theme.CenterBg))
                using (Pen cStroke = new Pen(_centerHovered
                    ? Color.FromArgb(0xC0, 0xF8, 0x71, 0x71)
                    : theme.DefaultStroke, (float)(1.5 * es)))
                {
                    g.FillEllipse(cFill, (float)(cx - rCenter), (float)(cy - rCenter), (float)(rCenter * 2), (float)(rCenter * 2));
                    g.DrawEllipse(cStroke, (float)(cx - rCenter), (float)(cy - rCenter), (float)(rCenter * 2), (float)(rCenter * 2));
                }

                // Glowing HUD compass radar arc around center circle following mouse angle
                if (_pointerVisible && !_centerHovered)
                {
                    float radarR = (float)(rCenter + 4.5 * es);
                    using (Pen radarGlow = new Pen(Color.FromArgb(70, theme.RadarColor.R, theme.RadarColor.G, theme.RadarColor.B), (float)(4.5 * es)))
                    using (Pen radarCore = new Pen(Color.FromArgb(235, theme.RadarColor.R, theme.RadarColor.G, theme.RadarColor.B), (float)(2.0 * es)))
                    {
                        radarGlow.StartCap = LineCap.Round;
                        radarGlow.EndCap = LineCap.Round;
                        radarCore.StartCap = LineCap.Round;
                        radarCore.EndCap = LineCap.Round;
                        RectangleF radarRect = new RectangleF((float)(cx - radarR), (float)(cy - radarR), radarR * 2, radarR * 2);
                        g.DrawArc(radarGlow, radarRect, _pointerAngleDeg - 21.0f, 42.0f);
                        g.DrawArc(radarCore, radarRect, _pointerAngleDeg - 21.0f, 42.0f);
                    }
                }

                // Center text
                string title = GetCenterTitle();
                string sub = GetCenterSubtitle();

                using (Font titleFont = new Font("Segoe UI", (float)(11.5 * es), FontStyle.Bold, GraphicsUnit.Pixel))
                using (Font subFont = new Font("Segoe UI", (float)(9.5 * es), FontStyle.Regular, GraphicsUnit.Pixel))
                using (SolidBrush titleBrush = new SolidBrush(theme.TitleText))
                using (SolidBrush subBrush = new SolidBrush(theme.SubText))
                using (StringFormat sfTitle = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
                {
                    RectangleF titleRect = new RectangleF((float)(cx - rCenter + 6 * es), (float)(cy - 16 * es), (float)(rCenter * 2 - 12 * es), (float)(16 * es));
                    RectangleF subRect = new RectangleF((float)(cx - rCenter + 6 * es), (float)(cy + 1 * es), (float)(rCenter * 2 - 12 * es), (float)(14 * es));
                    g.DrawString(title, titleFont, titleBrush, titleRect, sfTitle);
                    g.DrawString(sub, subFont, subBrush, subRect, sfTitle);
                }
            }

            if (IsHandleCreated)
            {
                NativeMethods.ApplyLayeredBitmap(Handle, _backBuffer, _currentLeft, _currentTop, masterAlpha);
            }
        }

        private string GetCenterTitle()
        {
            if (_hoveredIndex >= 0 && _hoveredIndex < _slots.Count)
            {
                return _slots[_hoveredIndex].Config.Label ?? _slots[_hoveredIndex].Direction;
            }
            string fileName = string.IsNullOrEmpty(_targetPath) ? "Demo File" : Path.GetFileName(_targetPath);
            return string.IsNullOrEmpty(fileName) ? (_targetPath ?? "Miyo") : fileName;
        }

        private string GetCenterSubtitle()
        {
            if (_centerHovered) return "✕ Đóng";
            if (_hoveredIndex >= 0 && _hoveredIndex < _slots.Count)
            {
                SliceConfig cfg = _slots[_hoveredIndex].Config;
                if (string.Equals(cfg.Action, "pdf_to_word", StringComparison.OrdinalIgnoreCase))
                {
                    return _targetIsPdf ? "Chuyển sang .docx" : "Chỉ dùng cho .pdf";
                }
                return "Click để chạy";
            }
            return string.IsNullOrEmpty(_fileSizeBadge) ? "Chọn lệnh" : _fileSizeBadge;
        }

        private static string FormatFileBadge(string path)
        {
            try
            {
                if (string.IsNullOrEmpty(path)) return "";
                if (Directory.Exists(path)) return "Thư mục";
                if (File.Exists(path))
                {
                    long bytes = new FileInfo(path).Length;
                    if (bytes < 1024) return bytes + " B";
                    if (bytes < 1024 * 1024) return (bytes / 1024.0).ToString("0.#") + " KB";
                    if (bytes < 1024L * 1024L * 1024L) return (bytes / (1024.0 * 1024.0)).ToString("0.0") + " MB";
                    return (bytes / (1024.0 * 1024.0 * 1024.0)).ToString("0.00") + " GB";
                }
            }
            catch { }
            return "";
        }

        private static GraphicsPath BuildWedgePath(double cx, double cy, double rIn, double rOut, double startDeg, double endDeg)
        {
            GraphicsPath path = new GraphicsPath();
            double sweep = endDeg - startDeg;
            float outerD = (float)(rOut * 2.0);
            float innerD = (float)(rIn * 2.0);

            path.AddArc((float)(cx - rOut), (float)(cy - rOut), outerD, outerD, (float)startDeg, (float)sweep);
            path.AddArc((float)(cx - rIn), (float)(cy - rIn), innerD, innerD, (float)endDeg, (float)(-sweep));
            path.CloseFigure();
            return path;
        }

        private static Color ParseColor(string hex, Color fallback)
        {
            try
            {
                if (!string.IsNullOrEmpty(hex))
                {
                    return ColorTranslator.FromHtml(hex);
                }
            }
            catch { }
            return fallback;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_animTimer != null)
                {
                    _animTimer.Stop();
                    _animTimer.Dispose();
                    _animTimer = null;
                }
                if (_backBuffer != null)
                {
                    _backBuffer.Dispose();
                    _backBuffer = null;
                }
            }
            base.Dispose(disposing);
        }
    }
}
