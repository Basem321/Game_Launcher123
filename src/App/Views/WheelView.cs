using System;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace RadialLauncher
{
    /// <summary>
    /// Custom-drawn radial wheel: center circle with the group name/icon,
    /// slices around it for each launchable item. Selection is by cursor
    /// angle from the center, not exact pixel position.
    /// </summary>
    public class WheelView : FrameworkElement
    {
        // Layout (DIPs) — driven by Theme Studio (theme.json)
        static double CenterRadius = 82;   // center circle
        static double InnerRadius = 92;    // ring inner edge
        static double DeadZone = 79;
        static double TileSizeBase = 50;
        static double AnimSpeed = 1;
        static double OpenEaseEx = 3;
        static double FontScale = 1;
        static string ThemeFont = "Segoe UI";

        GroupConfig _group;
        List<ItemConfig> _items;
        ImageSource[] _icons;
        ImageSource[][] _frIcons;          // franchise child icons per item
        int[] _frCount;                    // franchise child count per item
        ImageSource _groupIcon;
        double[] _hoverA;                 // smoothed hover 0..1 per slice
        int _targetHover = -1;

        string _centerMode;               // null | "gamble" | "back"
        int _subPT; int _subIT;           // popup hover target (parent idx / child idx)
        int _subPC; int _subIC;           // popup hover currently lit
        double _subA;                     // smoothed popup hover 0..1

        // Living covers: hovered game artwork in the centre + adaptive accent
        BitmapSource _art;
        BitmapSource[] _sliceArt;
        double[] _sliceArtFade;
        static readonly Brush _sliceBaseScrim = CreateFrozenScrim(125);
        static readonly Brush _sliceHoverScrim = CreateFrozenScrim(65);

        private static Brush CreateFrozenScrim(byte alpha)
        {
            var b = new SolidColorBrush(Color.FromArgb(alpha, 8, 4, 15));
            b.Freeze();
            return b;
        }

        int _artFor = -1;
        int _artSubFor = -1;
        Color _artAccent = Colors.Transparent;
        Color _groupAccent;

        // hover state
        int _lastHoverTarget = -1;
        int _lastSubHover = -1;
        volatile bool _artBusy;
        double _infoT;                    // "Living Covers" card fade
        bool _listening;                  // push-to-talk glow

        double _outer = 240;
        int _pageCount = 1;
        int _page = 0;
        double _slicePad = 1.6;           // degrees of gap between slices

        double _openT;
        double _closeT;
        bool _closing;
        double _centerHover;

        Color _accent = Color.FromRgb(0xFF, 0x7A, 0x2E);
        Color _accentBright;
        Color _targetAccent = Color.FromRgb(0xA8, 0x55, 0xF7);
        Color _currentAccent = Color.FromRgb(0xA8, 0x55, 0xF7);
        Color _targetAccentBright = Color.FromRgb(0xC0, 0x84, 0xFC);
        Color _currentAccentBright = Color.FromRgb(0xC0, 0x84, 0xFC);
        Typeface _typeFace;
        Typeface _typeFaceSmall;
        double _ppd = 1;

        // theme knobs
        bool _vivid;
        Color _baseFillIn, _baseFillOut, _hoverFillIn, _hoverFillOut;
        Color _sliceStroke, _hoverStroke, _centerIn, _centerOut, _centerStroke;
        double _sliceStrokeW = 1, _glowK = 1, _ringAlpha = 30, _bloomK = 1;
        double _accentHue;
        bool _glitch;
        int _frame;
        double _burstT = 0;   // red lightning on launch
        bool _ppdReady;

        public Point Center = new Point(0, 0);
        public bool CenterHover;

        public WheelView()
        {
            ApplyUITheme();
            _slicePad = Config.UITheme.Cur.SlicePad;
            ClipToBounds = false;
            _typeFace = new Typeface(new FontFamily(ThemeFont), FontStyles.Normal,
                FontWeights.SemiBold, FontStretches.Normal);
            _typeFaceSmall = new Typeface(new FontFamily(ThemeFont), FontStyles.Normal,
                FontWeights.Normal, FontStretches.Normal);
        }

        /// <summary>Pull geometry/style knobs from the Theme Studio export.</summary>
        static void ApplyUITheme()
        {
            var u = UITheme.Cur;
            CenterRadius = Clamp(u.CenterRadius, 60, 120);
            InnerRadius = CenterRadius + Clamp(u.InnerGap, 0, 44);
            DeadZone = CenterRadius * 0.96;
            TileSizeBase = Clamp(u.TileSize, 34, 72);
            AnimSpeed = Clamp(u.AnimSpeed, 0.4, 3);
            OpenEaseEx = u.OpenEase;
            FontScale = Clamp(u.FontScale, 0.75, 1.6);
            ThemeFont = string.IsNullOrEmpty(u.FontFamily) ? "Segoe UI" : u.FontFamily;
        }

        // ------------------------------------------------------------------
        // Setup
        // ------------------------------------------------------------------
        public void Setup(GroupConfig group, int pageCount)
        {
            _group = group;
            _pageCount = Math.Max(1, pageCount);
            _accent = Config.AccentColor(group == null ? null : group.Accent);
            _groupAccent = _accent;
            if (!string.IsNullOrEmpty(Config.UITheme.Cur.Accent))
                _accent = Config.AccentColor(Config.UITheme.Cur.Accent);
            byte r = _accent.R, g = _accent.G, b = _accent.B;
            _accentBright = Color.FromRgb(
                (byte)(r + (255 - r) * 30 / 100),
                (byte)(g + (255 - g) * 30 / 100),
                (byte)(b + (255 - b) * 30 / 100));
            _accentHue = HueDeg(_accent);
            ApplyTheme(group == null ? null : group.Theme);
            _centerMode = group == null ? null : (group.Center ?? "").Trim().ToLowerInvariant();
            if (_centerMode == "") _centerMode = null;
            if (group != null) _groupIcon = Icons.Get(group.IconPath);
        }

        public void SetPage(List<ItemConfig> items, int page)
        {
            _items = items ?? new List<ItemConfig>();
            _page = page;
            int n = _items.Count;
            _hoverA = new double[n];
            _icons = new ImageSource[n];
            _sliceArt = new BitmapSource[n];
            _sliceArtFade = new double[n];
            _frCount = new int[n];
            _frIcons = new ImageSource[n][];
            _art = null; _artFor = -1; _artSubFor = -1; _lastHoverTarget = -1; _lastSubHover = -1; _infoT = 0;
            for (int i = 0; i < n; i++)
            {
                string iconPath = !string.IsNullOrWhiteSpace(_items[i].IconPath) ? _items[i].IconPath : _items[i].Path;
                _icons[i] = Icons.Get(iconPath);
                if (_items[i].Franchise != null && _items[i].Franchise.Count > 0)
                {
                    _frCount[i] = Math.Min(6, _items[i].Franchise.Count);
                    _frIcons[i] = new ImageSource[_frCount[i]];
                    for (int j = 0; j < _frCount[i]; j++)
                    {
                        ItemConfig c = _items[i].Franchise[j];
                        _frIcons[i][j] = Icons.Get(c.IconPath ?? c.Path);
                    }
                }
            }
            double outer = Clamp(150.0 + 14.0 * n, 216, 300);
            _outer = outer;
            _targetHover = -1;
            _subPT = -1; _subIT = -1; _subPC = -1; _subIC = -1; _subA = 0;
        }

        /// <summary>Set which franchise pop-out slice the cursor points at (-1 = none).</summary>
        public void SetSubHover(int parent, int childIdx)
        {
            _subPT = parent;
            _subIT = childIdx;
        }

        public void SetSliceIcon(int index, ImageSource icon)
        {
            if (_icons != null && index >= 0 && index < _icons.Length)
            {
                _icons[index] = icon;
                InvalidateVisual();
            }
        }

        public void SetSliceArt(int index, BitmapSource art)
        {
            if (_sliceArt != null && index >= 0 && index < _sliceArt.Length)
            {
                _sliceArt[index] = art;
                _sliceArtFade[index] = SystemParameters.ClientAreaAnimation ? 0.0 : 1.0;
                InvalidateVisual();
            }
        }

        public void SetHoverArt(int index, BitmapSource art)
        {
            _art = art;
            _artFor = index;
            _artSubFor = -1;
            InvalidateVisual();
        }

        public void SetTransientHighlight(int sliceIndex)
        {
            _targetHover = sliceIndex;
            if (_hoverA != null)
            {
                for (int i = 0; i < _hoverA.Length; i++)
                {
                    _hoverA[i] = (i == sliceIndex) ? 1.0 : 0.0;
                }
            }
            InvalidateVisual();
        }

        // ------------------------------------------------------------------
        // Gradient / color helpers
        // ------------------------------------------------------------------
        public void SetGameAccent(string hex)
        {
            if (string.IsNullOrWhiteSpace(hex) || !AppSettings.Current.AccentColors)
            {
                _targetAccent = Color.FromRgb(0xA8, 0x55, 0xF7);
                _targetAccentBright = Color.FromRgb(0xC0, 0x84, 0xFC);
                return;
            }

            try
            {
                var c = (Color)ColorConverter.ConvertFromString(hex);
                _targetAccent = c;
                byte r = (byte)Math.Clamp(c.R + (255 - c.R) * 35 / 100, 0, 255);
                byte g = (byte)Math.Clamp(c.G + (255 - c.G) * 35 / 100, 0, 255);
                byte b = (byte)Math.Clamp(c.B + (255 - c.B) * 35 / 100, 0, 255);
                _targetAccentBright = Color.FromRgb(r, g, b);
            }
            catch
            {
                _targetAccent = Color.FromRgb(0xA8, 0x55, 0xF7);
                _targetAccentBright = Color.FromRgb(0xC0, 0x84, 0xFC);
            }
        }

        Brush WheelRadial(Color inner, Color outer)
        {
            RadialGradientBrush b = new RadialGradientBrush();
            b.MappingMode = BrushMappingMode.Absolute;
            b.Center = Center;
            b.GradientOrigin = Center;
            b.RadiusX = _outer;
            b.RadiusY = _outer;
            b.GradientStops.Add(new GradientStop(inner, 0.15));
            b.GradientStops.Add(new GradientStop(outer, 1.0));
            b.Freeze();
            return b;
        }

        double HueDeg(Color c)
        {
            double r = c.R / 255.0, g = c.G / 255.0, b = c.B / 255.0;
            double max = Math.Max(r, Math.Max(g, b));
            double min = Math.Min(r, Math.Min(g, b));
            if (max <= min || max <= 0) return 0;
            double d = max - min;
            double h;
            if (max == r) h = 60 * ((g - b) / d);
            else if (max == g) h = 60 * (2 + (b - r) / d);
            else h = 60 * (4 + (r - g) / d);
            if (h < 0) h += 360;
            return h;
        }

        double HueOf(int i)
        {
            double h = _accentHue + i * 47;
            h = h % 360;
            if (h < 0) h += 360;
            return h;
        }

        Color Hsv(double hDegrees, double s, double v, byte alpha)
        {
            double h = hDegrees % 360;
            if (h < 0) h += 360;
            double c = v * s;
            double x = c * (1 - Math.Abs((h / 60) % 2 - 1));
            double m = v - c;
            double r, g, b;
            if (h < 60) { r = c; g = x; b = 0; }
            else if (h < 120) { r = x; g = c; b = 0; }
            else if (h < 180) { r = 0; g = c; b = x; }
            else if (h < 240) { r = 0; g = x; b = c; }
            else if (h < 300) { r = x; g = 0; b = c; }
            else { r = c; g = 0; b = x; }
            return Color.FromArgb(
                alpha,
                (byte)((r + m) * 255),
                (byte)((g + m) * 255),
                (byte)((b + m) * 255));
        }

        Color SliceFillIn(int i) { return _vivid ? Hsv(HueOf(i), 0.62, 0.11, 255) : _baseFillIn; }
        Color SliceFillOut(int i) { return _vivid ? Hsv(HueOf(i), 0.66, 0.16, 255) : _baseFillOut; }
        Color HoverFillIn(int i) { return _vivid ? Hsv(HueOf(i), 0.70, 0.44, 255) : _hoverFillIn; }
        Color HoverFillOut(int i) { return _vivid ? Hsv(HueOf(i), 0.74, 0.60, 255) : _hoverFillOut; }

        static Geometry ArcGeometry(Point c, double r, double a0, double a1)
        {
            double span = a1 - a0;
            PathFigure f = new PathFigure();
            f.StartPoint = Polar(c, r, a0);
            f.Segments.Add(MakeArc(Polar(c, r, a1), r, span, SweepDirection.Clockwise));
            PathGeometry g = new PathGeometry();
            g.Figures.Add(f);
            if (g.CanFreeze) g.Freeze();
            return g;
        }

        public void BeginClose()
        {
            if (_closing) return;
            _closing = true;
            _targetHover = -1;
        }

        /// <summary>Flash + red lightning radiating from the centre (capri theme).</summary>
        public void TriggerBurst()
        {
            if (!_glitch) return;
            _burstT = 1;
        }

        public bool CloseDone { get { return _closing && _closeT >= 1 && _burstT <= 0; } }

        void ApplyTheme(string rawTheme)
        {
            string t = (rawTheme ?? "").Trim().ToLowerInvariant();
            if (t.Length == 0) t = "neon";

            Color accent = _accent, accentB = _accentBright;

            if (t == "glass")
            {
                _vivid = false;
                _baseFillIn = Color.FromArgb(46, 255, 255, 255);
                _baseFillOut = Color.FromArgb(80, 255, 255, 255);
                _hoverFillIn = Color.FromArgb(120, accent.R, accent.G, accent.B);
                _hoverFillOut = Color.FromArgb(205, accentB.R, accentB.G, accentB.B);
                _sliceStroke = Color.FromArgb(120, 255, 255, 255);
                _hoverStroke = Color.FromArgb(215, 255, 255, 255);
                _sliceStrokeW = 1.2;
                _glowK = 0.45;
                _ringAlpha = 70; _bloomK = 0.5;
                _centerIn = Color.FromArgb(54, 255, 255, 255);
                _centerOut = Color.FromArgb(26, 255, 255, 255);
                _centerStroke = Color.FromArgb(170, 255, 255, 255);
            }
            else if (t == "capri" || t == "glitch")
            {
                _glitch = true;
                _vivid = false;
                _baseFillIn = Color.FromArgb(215, 0x20, 0x12, 0x20);
                _baseFillOut = Color.FromArgb(240, 0x2A, 0x14, 0x2C);
                _hoverFillIn = Color.FromArgb(225, 0xFF, 0x36, 0x8C);
                _hoverFillOut = Color.FromArgb(245, 0xFF, 0x62, 0xA6);
                _sliceStroke = Color.FromArgb(70, 0x35, 0xFF, 0x9D);
                _hoverStroke = Color.FromArgb(230, 0xFF, 0x36, 0x8C);
                _sliceStrokeW = 1.4;
                _glowK = 1.1;
                _ringAlpha = 0; _bloomK = 1.15;
                _centerIn = Color.FromArgb(245, 0x18, 0x0E, 0x18);
                _centerOut = Color.FromArgb(255, 0x26, 0x11, 0x28);
                _centerStroke = Color.FromArgb(215, 0xFF, 0x36, 0x8C);
            }
            else if (t == "vivid")
            {
                _vivid = true;
                _sliceStroke = Color.FromArgb(130, 0, 0, 0);
                _hoverStroke = Color.FromArgb(200, 255, 255, 255);
                _sliceStrokeW = 2;
                _glowK = 0.7;
                _ringAlpha = 46; _bloomK = 0.85;
                _centerIn = Color.FromArgb(235, 0x1A, 0x1D, 0x26);
                _centerOut = Color.FromArgb(255, 0x0F, 0x11, 0x17);
                _centerStroke = Color.FromArgb(160, 255, 255, 255);
            }
            else if (t == "stealth")
            {
                _vivid = false;
                _baseFillIn = Color.FromArgb(255, 0x0C, 0x0E, 0x12);
                _baseFillOut = Color.FromArgb(255, 0x11, 0x14, 0x1A);
                _hoverFillIn = Color.FromArgb(90, accent.R, accent.G, accent.B);
                _hoverFillOut = Color.FromArgb(180, accent.R, accent.G, accent.B);
                _sliceStroke = Color.FromArgb(24, 255, 255, 255);
                _hoverStroke = Color.FromArgb(95, 255, 255, 255);
                _sliceStrokeW = 1;
                _glowK = 0.3;
                _ringAlpha = 14; _bloomK = 0.3;
                _centerIn = Color.FromArgb(255, 0x0A, 0x0C, 0x10);
                _centerOut = Color.FromArgb(255, 0x14, 0x16, 0x1C);
                _centerStroke = Color.FromArgb(70, 255, 255, 255);
            }
            else // neon (default)
            {
                _vivid = false;
                _baseFillIn = Color.FromArgb(214, 0x12, 0x14, 0x1B);
                _baseFillOut = Color.FromArgb(235, 0x18, 0x1C, 0x26);
                _hoverFillIn = Color.FromArgb(235, accent.R, accent.G, accent.B);
                _hoverFillOut = Color.FromArgb(245, accentB.R, accentB.G, accentB.B);
                _sliceStroke = Color.FromArgb(42, 255, 255, 255);
                _hoverStroke = FromAccentBright(205);
                _sliceStrokeW = 1;
                _glowK = 1;
                _ringAlpha = 30; _bloomK = 1;
                _centerIn = Color.FromArgb(242, 0x19, 0x1C, 0x25);
                _centerOut = Color.FromArgb(255, 0x10, 0x13, 0x1B);
                _centerStroke = FromAccentBright(200);
            }
        }

        Color FromAccentBright(byte alpha)
        {
            return Color.FromArgb(alpha, _accentBright.R, _accentBright.G, _accentBright.B);
        }

        public void BeginOpen()
        {
            _openT = 0;
        }

        // ------------------------------------------------------------------
        // Geometry helpers
        // ------------------------------------------------------------------
        static Point Polar(Point c, double r, double degrees)
        {
            var (x, y) = WheelGeometry.Polar(c.X, c.Y, r, degrees);
            return new Point(x, y);
        }

        double SliceCenterAngle(int index) =>
            WheelGeometry.SliceCenterAngle(index, _items == null ? 0 : _items.Count);

        /// <summary>Angle-based hit test: picks the slice the cursor points at.
        /// Accepts points slightly beyond the outer edge so franchise pop-out
        /// slices (which live there) keep their parent slice hovered.</summary>
        public int HitTest(Point p) =>
            WheelGeometry.HitTest(p.X, p.Y, Center.X, Center.Y, _items == null ? 0 : _items.Count, DeadZone, _outer);

        /// <summary>Hit test inside a franchise pop-out fan (the small slices that
        /// appear beyond the wheel edge when hovering a series).</summary>
        public bool TryFranchiseHit(Point p, out int parent, out int childIdx)
        {
            int n = _items == null ? 0 : _items.Count;
            return WheelGeometry.TryFranchiseHit(p.X, p.Y, Center.X, Center.Y, n, _frCount, _outer, out parent, out childIdx);
        }

        static double FanSpan(int childCount) => WheelGeometry.FanSpan(childCount);

        static double FanChildAngle(double parentAngle, double fan, int m, int j) =>
            WheelGeometry.FanChildAngle(parentAngle, fan, m, j);

        public bool IsCenter(Point p) =>
            WheelGeometry.IsCenter(p.X, p.Y, Center.X, Center.Y, CenterRadius);

        // ------------------------------------------------------------------
        // Animation frame
        // ------------------------------------------------------------------
        public bool Update(double dt, int rawHover)
        {
            dt *= 0.4 + 0.6 * AnimSpeed;   // Theme Studio speed knob
            _targetHover = _closing ? -1 : rawHover;
            if (_closing) _closeT = Math.Min(1, _closeT + dt / 0.13);
            else _openT = Math.Min(1, _openT + dt / 0.22);
            if (_burstT > 0) _burstT = Math.Max(0, _burstT - dt / 0.35);
            _frame++;

            double k = Math.Min(1, dt * 20);
            int n = _items == null ? 0 : _items.Count;
            bool hoverMoving = false;
            for (int i = 0; i < n; i++)
            {
                double target = i == _targetHover ? 1 : 0;
                _hoverA[i] += (target - _hoverA[i]) * k;
                if (Math.Abs(_hoverA[i] - target) > 0.003) hoverMoving = true;
            }
            double centerTarget = _closing ? 0 : (CenterHover ? 1 : 0);
            _centerHover += (centerTarget - _centerHover) * k;
            bool centerMoving = Math.Abs(_centerHover - centerTarget) > 0.003;

            // 250ms smooth transition for game accent color
            bool animateAccent = SystemParameters.ClientAreaAnimation;
            if (!animateAccent)
            {
                _currentAccent = _targetAccent;
                _currentAccentBright = _targetAccentBright;
            }
            else if (_currentAccent != _targetAccent)
            {
                double ak = Math.Min(1.0, dt / 0.25);
                _currentAccent = Lerp(_currentAccent, _targetAccent, ak);
                _currentAccentBright = Lerp(_currentAccentBright, _targetAccentBright, ak);
                if (Math.Abs(_currentAccent.R - _targetAccent.R) > 1 ||
                    Math.Abs(_currentAccent.G - _targetAccent.G) > 1 ||
                    Math.Abs(_currentAccent.B - _targetAccent.B) > 1)
                {
                    hoverMoving = true;
                }
                else
                {
                    _currentAccent = _targetAccent;
                    _currentAccentBright = _targetAccentBright;
                }
            }

            // hovered game changed -> start artwork load, reset info card
            if (_targetHover != _lastHoverTarget)
            {
                _lastHoverTarget = _targetHover;
                _lastSubHover = _subIT;
                HoverGameChanged(_targetHover);
            }
            else if (_subIT != _lastSubHover)
            {
                _lastSubHover = _subIT;
                if (_targetHover >= 0 && _subIT >= 0)
                {
                    HoverSubChanged(_targetHover, _subIT);
                }
                else if (_targetHover >= 0 && _artSubFor >= 0)
                {
                    HoverGameChanged(_targetHover);
                }
            }
            double infoTarget = (_targetHover >= 0 && !_closing) ? 1 : 0;
            _infoT += (infoTarget - _infoT) * Math.Min(1, dt * 14);

            // franchise pop-out slice hover (resets when the cursor switches slices)
            if (_subPT != _subPC || _subIT != _subIC)
            {
                _subPC = _subPT;
                _subIC = _subIT;
                _subA = 0;
            }
            double subTarget = _subIC >= 0 ? 1 : 0;
            _subA += (subTarget - _subA) * Math.Min(1, dt * 26);

            bool fadeMoving = false;
            if (_sliceArtFade != null)
            {
                bool anim = SystemParameters.ClientAreaAnimation;
                for (int i = 0; i < _sliceArtFade.Length; i++)
                {
                    if (_sliceArtFade[i] < 1.0)
                    {
                        if (!anim)
                        {
                            _sliceArtFade[i] = 1.0;
                        }
                        else
                        {
                            _sliceArtFade[i] = Math.Min(1.0, _sliceArtFade[i] + dt / 0.25);
                            if (_sliceArtFade[i] < 1.0) fadeMoving = true;
                        }
                    }
                }
            }

            bool isOpening = !_closing && _openT < 1.0;
            bool isClosing = _closing && !CloseDone;
            bool isBursting = _burstT > 0.001;
            bool subMoving = Math.Abs(_subA - subTarget) > 0.01;

            return isOpening || isClosing || isBursting || hoverMoving || centerMoving || subMoving || fadeMoving;
        }

        // ------------------------------------------------------------------
        // Living covers: artwork of the hovered game in the centre + adaptive accent
        // ------------------------------------------------------------------
        void HoverGameChanged(int i)
        {
            if (i < 0 || _items == null || i >= _items.Count)
            {
                DropArt();
                return;
            }
            if (_artFor == i && _artSubFor == -1) return;
            string artPath = Config.ArtFor(_items[i].Label);
            if (artPath == null)
            {
                if (_artFor != i) DropArt();
                return;
            }
            if (_artBusy) return;
            _artBusy = true;
            int idx = i;
            string path = artPath;
            System.Threading.ThreadPool.QueueUserWorkItem(delegate
            {
                BitmapSource img = null;
                Color acc = Colors.Transparent;
                try
                {
                    img = LoadArtScaled(path);
                    acc = Config.AverageColor(path);
                }
                catch { img = null; }
                Dispatcher.BeginInvoke(new Action(delegate
                {
                    _artBusy = false;
                    if (_targetHover != idx || _subIT >= 0) return;
                    _art = img;
                    _artFor = idx;
                    _artSubFor = -1;
                    _artAccent = acc;
                    ApplyArtAccent(acc);
                    InvalidateVisual();
                }));
            });
        }

        void HoverSubChanged(int parent, int child)
        {
            if (parent < 0 || _items == null || parent >= _items.Count) { DropArt(); return; }
            if (_items[parent].Franchise == null || child < 0 || child >= _items[parent].Franchise.Count)
            {
                DropArt();
                return;
            }
            if (_artFor == parent && _artSubFor == child) return;
            string artPath = Config.ArtFor(_items[parent].Franchise[child].Label);
            if (artPath == null)
            {
                DropArt();
                return;
            }
            if (_artBusy) return;
            _artBusy = true;
            int p = parent, c = child;
            string path = artPath;
            System.Threading.ThreadPool.QueueUserWorkItem(delegate
            {
                BitmapSource img = null;
                Color acc = Colors.Transparent;
                try
                {
                    img = LoadArtScaled(path);
                    acc = Config.AverageColor(path);
                }
                catch { img = null; }
                Dispatcher.BeginInvoke(new Action(delegate
                {
                    _artBusy = false;
                    if (_targetHover != p || _subIT != c) return;
                    _art = img;
                    _artFor = p;
                    _artSubFor = c;
                    _artAccent = acc;
                    ApplyArtAccent(acc);
                    InvalidateVisual();
                }));
            });
        }

        void DropArt()
        {
            if (_art != null || _artFor != -1)
            {
                _art = null;
                _artFor = -1;
                _artSubFor = -1;
                ApplyArtAccent(Colors.Transparent);
            }
        }

        static BitmapSource LoadArtScaled(string path)
        {
            BitmapImage bi = new BitmapImage();
            bi.BeginInit();
            bi.CacheOption = BitmapCacheOption.OnLoad;
            bi.DecodePixelWidth = 320;
            bi.UriSource = new Uri(path);
            bi.EndInit();
            if (bi.CanFreeze) bi.Freeze();
            return bi;
        }

        void ReapplyThemeColors()
        {
            byte r = _accent.R, g = _accent.G, b = _accent.B;
            _accentBright = Color.FromRgb(
                (byte)(r + (255 - r) * 30 / 100),
                (byte)(g + (255 - g) * 30 / 100),
                (byte)(b + (255 - b) * 30 / 100));
            _accentHue = HueDeg(_accent);
            ApplyTheme(_group == null ? null : _group.Theme);
        }

        void ApplyArtAccent(Color c)
        {
            if (!Config.UITheme.Cur.Adaptive)
            {
                if (_accent != _groupAccent && _groupAccent.A > 0) { _accent = _groupAccent; ReapplyThemeColors(); }
                return;
            }
            if (c == Colors.Transparent || c.A == 0)
            {
                if (_accent != _groupAccent) { _accent = _groupAccent; ReapplyThemeColors(); }
                return;
            }
            Color boost = Config.EnrichAccent(c);
            if (_accent.R != boost.R || _accent.G != boost.G || _accent.B != boost.B)
            {
                _accent = boost;
                ReapplyThemeColors();
            }
        }

        public bool Listening
        {
            set { _listening = value; }
        }

        // ------------------------------------------------------------------
        // Rendering
        // ------------------------------------------------------------------
        static double EaseOutCubic(double t) { double u = 1 - t; return 1 - u * u * u; }
        static double EaseInCubic(double t) { return t * t * t; }

        static double Clamp(double v, double lo, double hi)
        {
            return v < lo ? lo : (v > hi ? hi : v);
        }

        static Color Lerp(Color a, Color b, double t)
        {
            t = Clamp(t, 0, 1);
            return Color.FromArgb(
                (byte)(a.A + (b.A - a.A) * t),
                (byte)(a.R + (b.R - a.R) * t),
                (byte)(a.G + (b.G - a.G) * t),
                (byte)(a.B + (b.B - a.B) * t));
        }

        static Brush Solid(Color c)
        {
            Brush b = new SolidColorBrush(c);
            if (b.CanFreeze) b.Freeze();
            return b;
        }

        protected override void OnRender(DrawingContext dc)
        {
            int n = _items == null ? 0 : _items.Count;
            double fade = EaseOutCubic(_openT) * (1 - EaseInCubic(_closeT));
            if (fade < 0.003 || n == 0) return;

            if (!_ppdReady)
            {
                try { _ppd = VisualTreeHelper.GetDpi(this).PixelsPerDip; }
                catch { _ppd = 1; }
                _ppdReady = true;
            }

            double scale = 0.82 + 0.18 * EaseOutCubic(_openT) - 0.10 * EaseInCubic(_closeT);

            dc.PushOpacity(fade);
            DrawDim(dc);
            dc.PushTransform(new ScaleTransform(scale, scale, Center.X, Center.Y));
            DrawBloom(dc);
            DrawSlices(dc, n);
            DrawUniverseLinks(dc, n);
            DrawItems(dc, n);
            DrawFranchisePopups(dc, n);
            DrawConstellations(dc, n);
            DrawPlaytimeWedge(dc, n);
            DrawCenter(dc);
            // DrawInfoCard(dc, n); // Replaced by modern Hero Card
            DrawFooter(dc, n);
            DrawListening(dc);
            dc.Pop();
            dc.Pop();

            if (_burstT > 0) DrawBurst(dc);
        }

        void DrawBurst(DrawingContext dc)
        {
            double power = 1 - _burstT;                 // 0 -> 1 over the burst
            dc.PushOpacity(Math.Min(1, _burstT * 1.6));

            // red flash bloom
            double R = _outer * (0.45 + 1.5 * power);
            RadialGradientBrush rb = new RadialGradientBrush();
            rb.MappingMode = BrushMappingMode.Absolute;
            rb.Center = Center;
            rb.GradientOrigin = Center;
            rb.RadiusX = R;
            rb.RadiusY = R;
            rb.GradientStops.Add(new GradientStop(Color.FromArgb(0x64, 0xFF, 0x31, 0x41), 0));
            rb.GradientStops.Add(new GradientStop(Color.FromArgb(0, 0xFF, 0x31, 0x41), 1));
            rb.Freeze();
            dc.DrawEllipse(rb, null, Center, R, R);

            // jagged red lightning bolts radiating from the centre
            Random rnd = new Random(_frame * 31 + 7);
            for (int b = 0; b < 7; b++)
            {
                double angle = b * (360.0 / 7) + rnd.Next(-16, 17);
                Geometry bolt = BoltGeometry(Center, CenterRadius * 0.35, _outer * 1.18, angle, rnd);
                Pen pen = new Pen(Solid(Color.FromArgb(230, 0xFF, 0x31, 0x41)), 2.4);
                if (pen.CanFreeze) pen.Freeze();
                Pen glow = new Pen(Solid(Color.FromArgb(90, 0xFF, 0x31, 0x41)), 8);
                if (glow.CanFreeze) glow.Freeze();
                dc.DrawGeometry(null, glow, bolt);
                dc.DrawGeometry(null, pen, bolt);
            }

            // white core flash
            dc.DrawEllipse(Solid(Color.FromArgb((byte)(0x40 * _burstT), 0xFF, 0xFF, 0xFF)),
                null, Center, CenterRadius, CenterRadius);
            dc.Pop();
        }

        static Geometry BoltGeometry(Point c, double rStart, double rEnd, double angleDeg, Random rnd)
        {
            PathFigure f = new PathFigure();
            f.StartPoint = Polar(c, rStart, angleDeg);
            int seg = 5;
            for (int s = 1; s <= seg; s++)
            {
                double fr = (double)s / seg;
                double radius = rStart + (rEnd - rStart) * fr;
                double jag = (1 - fr) * 9 + 3;         // reduce jitter near the tip
                double a = angleDeg + rnd.NextDouble() * jag * 2 - jag;
                LineSegment seg2Line = new LineSegment();
                seg2Line.Point = Polar(c, radius, a);
                f.Segments.Add(seg2Line);
            }
            PathGeometry g = new PathGeometry();
            g.Figures.Add(f);
            if (g.CanFreeze) g.Freeze();
            return g;
        }

        void DrawDim(DrawingContext dc)
        {
            // Soft local vignette centered on the wheel so wheel text/icons are crisp,
            // while allowing the cinematic background artwork to shine through.
            double R = _outer * 1.65;
            RadialGradientBrush dim = new RadialGradientBrush();
            dim.MappingMode = BrushMappingMode.Absolute;
            dim.Center = Center;
            dim.GradientOrigin = Center;
            dim.RadiusX = R;
            dim.RadiusY = R;
            dim.GradientStops.Add(new GradientStop(Color.FromArgb(0x80, 0, 0, 0), 0.0));
            dim.GradientStops.Add(new GradientStop(Color.FromArgb(0x40, 0, 0, 0), 0.70));
            dim.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 1.0));
            dim.Freeze();
            dc.DrawRectangle(dim, null, new Rect(0, 0, ActualWidth, ActualHeight));
        }

        void DrawBloom(DrawingContext dc)
        {
            if (_bloomK <= 0.01) return;
            double R = _outer * (1.25 + 0.3 * _bloomK);
            RadialGradientBrush bloom = new RadialGradientBrush();
            bloom.MappingMode = BrushMappingMode.Absolute;
            bloom.Center = Center;
            bloom.GradientOrigin = Center;
            bloom.RadiusX = R;
            bloom.RadiusY = R;
            Color c = Color.FromArgb((byte)(0x2A * Math.Min(1.4, _bloomK)), _accent.R, _accent.G, _accent.B);
            Color c0 = Color.FromArgb(0x00, _accent.R, _accent.G, _accent.B);
            bloom.GradientStops.Add(new GradientStop(c, 0.0));
            bloom.GradientStops.Add(new GradientStop(c0, 1.0));
            bloom.Freeze();
            dc.DrawEllipse(bloom, null, Center, R, R);
        }

        static Geometry SliceGeometry(Point c, double r0, double r1, double a0, double a1)
        {
            double span = a1 - a0;
            if (span >= 359.9)
            {
                CombinedGeometry ring = new CombinedGeometry(GeometryCombineMode.Exclude,
                    new EllipseGeometry(c, r1, r1), new EllipseGeometry(c, r0, r0));
                if (ring.CanFreeze) ring.Freeze();
                return ring;
            }

            PathFigure f = new PathFigure();
            f.StartPoint = Polar(c, r1, a0);
            f.Segments.Add(MakeArc(Polar(c, r1, a1), r1, span, SweepDirection.Clockwise));
            LineSegment line1 = new LineSegment();
            line1.Point = Polar(c, r0, a1);
            f.Segments.Add(line1);
            f.Segments.Add(MakeArc(Polar(c, r0, a0), r0, span, SweepDirection.Counterclockwise));
            f.IsClosed = true;

            PathGeometry geo = new PathGeometry();
            geo.Figures.Add(f);
            if (geo.CanFreeze) geo.Freeze();
            return geo;
        }

        static ArcSegment MakeArc(Point point, double radius, double spanDeg, SweepDirection sweep)
        {
            ArcSegment arc = new ArcSegment();
            arc.Point = point;
            arc.Size = new Size(radius, radius);
            arc.RotationAngle = spanDeg;
            arc.SweepDirection = sweep;
            arc.IsLargeArc = spanDeg > 180;
            return arc;
        }

        void DrawSlices(DrawingContext dc, int n)
        {
            double sliceSpan = 360.0 / n;
            double pad = Math.Min(_slicePad, sliceSpan * 0.25);

            // soft drop shadow under the whole wheel for depth
            RadialGradientBrush shadow = new RadialGradientBrush();
            shadow.MappingMode = BrushMappingMode.Absolute;
            shadow.Center = Center;
            shadow.GradientOrigin = Center;
            shadow.RadiusX = _outer + 26;
            shadow.RadiusY = _outer + 26;
            shadow.GradientStops.Add(new GradientStop(Color.FromArgb(95, 0, 0, 0), 0.93));
            shadow.GradientStops.Add(new GradientStop(Color.FromArgb(0, 0, 0, 0), 1.0));
            shadow.Freeze();
            dc.DrawEllipse(shadow, null, Center, _outer + 26, _outer + 26);

            for (int i = 0; i < n; i++)
            {
                double h = _hoverA[i];
                double center = SliceCenterAngle(i);
                double a0 = center - sliceSpan * 0.5 + pad;
                double a1 = center + sliceSpan * 0.5 - pad;
                double r1 = _outer + 14 * h;
                Geometry geo = SliceGeometry(Center, InnerRadius, r1, a0, a1);

                Brush fill = WheelRadial(
                    Lerp(SliceFillIn(i), HoverFillIn(i), h),
                    Lerp(SliceFillOut(i), HoverFillOut(i), h));
                Color strokeCol = Lerp(_sliceStroke, _hoverStroke, h);
                Pen pen = new Pen(Solid(strokeCol), _sliceStrokeW + 1.2 * h);
                if (pen.CanFreeze) pen.Freeze();
                dc.DrawGeometry(fill, pen, geo);

                // Draw slice artwork thumbnail (55% opacity unhovered, 1.0 brightness + 1.04 scale when hovered)
                BitmapSource art = (_sliceArt != null && i < _sliceArt.Length) ? _sliceArt[i] : null;
                if (art == null && h > 0.05 && _art != null && i == _targetHover) art = _art;

                if (art != null && AppSettings.Current.SlideArtwork)
                {
                    double fade = (_sliceArtFade != null && i < _sliceArtFade.Length) ? _sliceArtFade[i] : 1.0;
                    double artOpacity = (0.55 + 0.45 * h) * fade;
                    if (artOpacity > 0.01)
                    {
                        dc.PushClip(geo);
                        dc.PushOpacity(artOpacity);

                        Rect bounds = geo.Bounds;
                        double iw = art.PixelWidth <= 0 ? 480 : art.PixelWidth;
                        double ih = art.PixelHeight <= 0 ? 270 : art.PixelHeight;
                        double scale = 1.0 + 0.04 * h;
                        double fit = Math.Max(bounds.Width / iw, bounds.Height / ih) * scale;
                        double dw = iw * fit;
                        double dh = ih * fit;
                        Point midPoint = new Point(bounds.X + bounds.Width * 0.5, bounds.Y + bounds.Height * 0.5);
                        dc.DrawImage(art, new Rect(midPoint.X - dw * 0.5, midPoint.Y - dh * 0.5, dw, dh));

                        // Scrim overlay so logo and text are crystal clear
                        Brush scrim = h > 0.5 ? _sliceHoverScrim : _sliceBaseScrim;
                        dc.DrawGeometry(scrim, null, geo);

                        dc.Pop(); // opacity
                        dc.Pop(); // clip
                    }
                }

                // intense neon glow border on the active/hovered slice
                if (h > 0.02)
                {
                    Pen neonOuter = new Pen(Solid(Color.FromArgb((byte)(120 * h), _currentAccentBright.R, _currentAccentBright.G, _currentAccentBright.B)), 5.5 * h);
                    if (neonOuter.CanFreeze) neonOuter.Freeze();
                    dc.DrawGeometry(null, neonOuter, geo);

                    Pen neonInner = new Pen(Solid(Color.FromArgb((byte)(240 * h), _currentAccent.R, _currentAccent.G, _currentAccent.B)), 2.8 + 1.2 * h);
                    if (neonInner.CanFreeze) neonInner.Freeze();
                    dc.DrawGeometry(null, neonInner, geo);
                }

                // accent glow around a hovered slice
                if (h > 0.02 && _glowK > 0.01)
                {
                    Pen glowPen = new Pen(
                        Solid(Color.FromArgb((byte)(0x38 * _glowK * h), _accent.R, _accent.G, _accent.B)),
                        (6 + 6 * h) * _glowK);
                    if (glowPen.CanFreeze) glowPen.Freeze();
                    dc.DrawGeometry(null, glowPen, geo);
                }

                // bright stroke along the outer edge of the hovered slice
                if (h > 0.02)
                {
                    Pen edge = new Pen(
                        Solid(Lerp(Colors.Transparent,
                            h > 0.02 ? _hoverStroke : Colors.Transparent, 0.6 * h)), 2.4);
                    if (edge.CanFreeze) edge.Freeze();
                    dc.DrawGeometry(null, edge, ArcGeometry(Center, r1 - 1.4, a0, a1));
                }

                // capri: datamosh ghost copies on random slices
                if (_glitch)
                {
                    Random rnd = new Random(_frame * 131 + i * 104729);
                    int roll = rnd.Next(0, 100);
                    int chance = i == _targetHover ? 26 : 10;
                    if (roll < chance)
                    {
                        double dx = rnd.Next(-9, 10) * (1.0 + 1.6 * h);
                        double dy = rnd.Next(-4, 5) * (1.0 + 0.8 * h);
                        dc.PushTransform(new TranslateTransform(dx, dy));
                        dc.DrawGeometry(Solid(Color.FromArgb(64, 0x35, 0xFF, 0x9D)), null, geo);
                        dc.Pop();
                        if (roll < chance / 3)
                        {
                            dx = rnd.Next(-12, 13);
                            dc.PushTransform(new TranslateTransform(dx, dy * 0.5));
                            dc.DrawGeometry(Solid(Color.FromArgb(46, 0xFF, 0x36, 0x8C)), null, geo);
                            dc.Pop();
                        }
                    }
                }
            }

            // theme ring just outside the wheel
            if (_ringAlpha > 0)
            {
                dc.DrawEllipse(null,
                    new Pen(Solid(Color.FromArgb((byte)_ringAlpha, 0xFF, 0xFF, 0xFF)), 1),
                    Center, _outer + 5, _outer + 5);
            }
            else if (_glitch)
            {
                // capri: fractured green dashes
                Pen dash = new Pen(Solid(Color.FromArgb(150, 0x35, 0xFF, 0x9D)), 1.4);
                dash.DashStyle = DashStyles.Dash;
                if (dash.CanFreeze) dash.Freeze();
                dc.DrawEllipse(null, dash, Center, _outer + 5, _outer + 5);
            }
        }

        void DrawItems(DrawingContext dc, int n)
        {
            double mid = (InnerRadius + _outer) * 0.5;
            double chord = 2.0 * mid * Math.Sin(Math.PI / n);
            double radialSpan = _outer - InnerRadius;
            double maxW = Clamp(chord * 0.85, 75, 145);
            double maxH = Clamp(radialSpan * 0.65, 45, 80);

            for (int i = 0; i < n; i++)
            {
                double h = _hoverA[i];
                double angle = SliceCenterAngle(i);
                double r = mid + 12 * h;
                Point anchor = Polar(Center, r, angle);

                ImageSource icon = (_icons != null && i < _icons.Length) ? _icons[i] : null;
                string label = (_items != null && i < _items.Count && _items[i] != null) ? (_items[i].Label ?? "") : "";

                if (icon != null)
                {
                    double iw = icon.Width <= 0 ? maxW : icon.Width;
                    double ih = icon.Height <= 0 ? maxH : icon.Height;
                    double fit = Math.Min(maxW / iw, maxH / ih) * 0.7 * (1.0 + 0.08 * h);
                    double dw = iw * fit;
                    double dh = ih * fit;
                    Rect ir = new Rect(anchor.X - dw * 0.5, anchor.Y - dh * 0.5, dw, dh);

                    // Soft dark radial backing glow for contrast
                    RadialGradientBrush backGlow = new RadialGradientBrush();
                    backGlow.MappingMode = BrushMappingMode.Absolute;
                    backGlow.Center = anchor;
                    backGlow.GradientOrigin = anchor;
                    backGlow.RadiusX = dw * 0.7;
                    backGlow.RadiusY = dh * 0.7;
                    backGlow.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(160 + 60 * h), 10, 6, 16), 0.25));
                    backGlow.GradientStops.Add(new GradientStop(Color.FromArgb(0, 10, 6, 16), 1.0));
                    backGlow.Freeze();
                    dc.DrawEllipse(backGlow, null, anchor, dw * 0.7, dh * 0.7);

                    dc.DrawImage(icon, ir);
                }
                else
                {
                    // Clean cinematic typography for game title
                    Color textCol = Lerp(Color.FromArgb(235, 235, 230, 245), Colors.White, h);
                    FormattedText ft = new FormattedText(label,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        new Typeface(new FontFamily("Segoe UI Variable Display, Segoe UI, Arial"), FontStyles.Normal, FontWeights.Bold, FontStretches.Normal),
                        13.5 * FontScale, Solid(textCol), _ppd);
                    ft.MaxTextWidth = maxW;
                    ft.MaxTextHeight = maxH;
                    ft.Trimming = TextTrimming.WordEllipsis;
                    ft.TextAlignment = TextAlignment.Center;

                    FormattedText shadowFt = new FormattedText(label,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        new Typeface(new FontFamily("Segoe UI Variable Display, Segoe UI, Arial"), FontStyles.Normal, FontWeights.Bold, FontStretches.Normal),
                        13.5 * FontScale, Solid(Color.FromArgb((byte)(220 + 35 * h), 0, 0, 0)), _ppd);
                    shadowFt.MaxTextWidth = maxW;
                    shadowFt.MaxTextHeight = maxH;
                    shadowFt.Trimming = TextTrimming.WordEllipsis;
                    shadowFt.TextAlignment = TextAlignment.Center;

                    dc.DrawText(shadowFt, new Point(anchor.X - maxW * 0.5 + 1.2, anchor.Y - ft.Height * 0.5 + 1.2));
                    dc.DrawText(ft, new Point(anchor.X - maxW * 0.5, anchor.Y - ft.Height * 0.5));
                }

                // franchise badge: how many more games this series hides
                if (_frCount != null && i < _frCount.Length && _frCount[i] > 0)
                {
                    int extra = _frCount[i];
                    Point bc = new Point(anchor.X + maxW * 0.42, anchor.Y - maxH * 0.42);
                    double br = 9 + 1.5 * h;
                    RadialGradientBrush bg = new RadialGradientBrush();
                    bg.MappingMode = BrushMappingMode.Absolute;
                    bg.Center = bc;
                    bg.GradientOrigin = bc;
                    bg.RadiusX = br; bg.RadiusY = br;
                    bg.GradientStops.Add(new GradientStop(Color.FromArgb(255, _accentBright.R, _accentBright.G, _accentBright.B), 0));
                    bg.GradientStops.Add(new GradientStop(Color.FromArgb(255, _accent.R, _accent.G, _accent.B), 1));
                    bg.Freeze();
                    dc.DrawEllipse(bg, new Pen(Solid(Color.FromArgb(200, 0, 0, 0)), 1.2), bc, br, br);
                    FormattedText bf = new FormattedText("+" + extra, CultureInfo.CurrentUICulture,
                        FlowDirection.LeftToRight, _typeFace, 9.5 * FontScale, Solid(Colors.White), _ppd);
                    bf.TextAlignment = TextAlignment.Center;
                    dc.DrawText(bf, new Point(bc.X, bc.Y - bf.Height * 0.5));
                }
            }
        }

        // ------------------------------------------------------------------
        // Franchise pop-outs: small slices beyond the wheel edge that appear
        // when hovering a slice whose game belongs to a series.
        // ------------------------------------------------------------------
        void DrawFranchisePopups(DrawingContext dc, int n)
        {
            if (_frCount == null) return;
            double sliceSpan = 360.0 / n;

            for (int i = 0; i < n; i++)
            {
                int m = _frCount[i];
                if (m == 0) continue;
                double h = _hoverA[i];
                if (h < 0.03) continue;
                double tIdx = EaseOutCubic(Clamp(h, 0, 1));
                double fan = FanSpan(m);
                double parentAngle = SliceCenterAngle(i);
                double r0 = _outer - 4 + 10 * tIdx;
                double r1 = _outer + 6 + 50 * tIdx;
                double midR = (r0 + r1) * 0.5;

                for (int j = 0; j < m; j++)
                {
                    // tiny stagger so the fan pops in like a fan of cards
                    double tj = EaseOutCubic(Clamp(h * 1.25 - j * 0.08, 0, 1));
                    if (tj <= 0.01) continue;
                    double a = FanChildAngle(parentAngle, fan, m, j);
                    double span = fan / m;
                    double a0 = a - span * 0.5 + 0.9;
                    double a1 = a + span * 0.5 - 0.9;

                    bool lit = _subA > 0.01 && _subPC == i && _subIC == j;
                    double litT = lit ? EaseOutCubic(_subA) : 0;

                    Geometry wedge = SliceGeometry(Center, r0, r1 + 6 * litT, a0, a1);
                    Color fillIn = Lerp(
                        Color.FromArgb((byte)(70 * tj), _accent.R, _accent.G, _accent.B),
                        Color.FromArgb((byte)(190 * tj), _accentBright.R, _accentBright.G, _accentBright.B), litT);
                    Color fillOut = Lerp(
                        Color.FromArgb((byte)(120 * tj), _accent.R, _accent.G, _accent.B),
                        Color.FromArgb(230, _accentBright.R, _accentBright.G, _accentBright.B), litT);
                    dc.DrawGeometry(WheelRadial(fillIn, fillOut),
                        new Pen(Solid(Color.FromArgb((byte)((120 + 110 * litT) * tj), 255, 255, 255)), 1.2),
                        wedge);

                    // icon tile at the wedge's mid-radius
                    double rr = midR + 4 * litT;
                    Point anchor = Polar(Center, rr, a);
                    double tile = 18 + 8 * tj + 3 * litT;
                    Rect tr = new Rect(anchor.X - tile * 0.5, anchor.Y - tile * 0.5, tile, tile);
                    double corner = tile * 0.24;
                    Geometry shadowGeo = RoundedRect(new Rect(tr.X + 1, tr.Y + 2, tr.Width, tr.Height), corner);
                    dc.PushOpacity(tj);
                    dc.DrawGeometry(Solid(Color.FromArgb(60, 0, 0, 0)), null, shadowGeo);
                    Geometry clipGeo = RoundedRect(tr, corner);
                    dc.PushClip(clipGeo);
                    ImageSource icon = _frIcons[i][j];
                    if (icon != null)
                    {
                        double iw = icon.Width <= 0 ? tile : icon.Width;
                        double ih = icon.Height <= 0 ? tile : icon.Height;
                        double fit = Math.Min(tile / iw, tile / ih);
                        dc.DrawImage(icon, new Rect(
                            anchor.X - iw * fit * 0.5, anchor.Y - ih * fit * 0.5,
                            iw * fit, ih * fit));
                    }
                    else
                    {
                        DrawMonogram(dc, _items[i].Franchise[j].Label, anchor.X, anchor.Y);
                    }
                    dc.Pop(); // clip

                    // small label just beyond the wedge's outer edge
                    double labelR = r1 + 12 + 6 * litT;
                    Point lp = Polar(Center, labelR, a);
                    FormattedText lf = new FormattedText(_items[i].Franchise[j].Label,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        _typeFaceSmall, 9 * FontScale, Solid(Color.FromArgb((byte)(205 * tj), 0xE8, 0xE9, 0xF0)), _ppd);
                    lf.MaxTextWidth = Math.Max(46, span * labelR * Math.PI / 180.0 * 1.6);
                    lf.MaxTextHeight = 12 * FontScale;
                    lf.Trimming = TextTrimming.CharacterEllipsis;
                    lf.TextAlignment = TextAlignment.Center;
                    dc.PushOpacity(tj);
                    dc.DrawText(lf, new Point(lp.X - lf.MaxTextWidth * 0.5, lp.Y - lf.Height * 0.5));
                    dc.Pop();
                }
            }
        }

        static Geometry RoundedRect(Rect r, double radius)
        {
            double d = radius * 2;
            PathFigure f = new PathFigure();
            f.StartPoint = new Point(r.X + radius, r.Y);
            f.Segments.Add(new LineSegment(new Point(r.Right - radius, r.Y), true));
            f.Segments.Add(new QuadraticBezierSegment(new Point(r.Right, r.Y), new Point(r.Right, r.Y + radius), true));
            f.Segments.Add(new LineSegment(new Point(r.Right, r.Bottom - radius), true));
            f.Segments.Add(new QuadraticBezierSegment(new Point(r.Right, r.Bottom), new Point(r.Right - radius, r.Bottom), true));
            f.Segments.Add(new LineSegment(new Point(r.X + radius, r.Bottom), true));
            f.Segments.Add(new QuadraticBezierSegment(new Point(r.X, r.Bottom), new Point(r.X, r.Bottom - radius), true));
            f.Segments.Add(new LineSegment(new Point(r.X, r.Y + radius), true));
            f.Segments.Add(new QuadraticBezierSegment(new Point(r.X, r.Y), new Point(r.X + radius, r.Y), true));
            f.IsClosed = true;
            PathGeometry g = new PathGeometry();
            g.Figures.Add(f);
            if (g.CanFreeze) g.Freeze();
            return g;
        }

        void DrawMonogram(DrawingContext dc, string label, double cx, double cy)
        {
            string letter = string.IsNullOrEmpty(label) ? "?" : label.Substring(0, 1).ToUpperInvariant();
            var ft = new FormattedText(letter, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                _typeFace, 17 * FontScale, Solid(Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF)), _ppd);
            dc.DrawText(ft, new Point(cx - ft.Width * 0.5, cy - ft.Height * 0.5));
        }



        void DrawCinematicStar(DrawingContext dc, Point c, double size, Color col)
        {
            PathFigure fig = new PathFigure();
            fig.StartPoint = new Point(c.X, c.Y - size);
            fig.Segments.Add(new BezierSegment(
                new Point(c.X + size * 0.15, c.Y - size * 0.15),
                new Point(c.X + size * 0.15, c.Y - size * 0.15),
                new Point(c.X + size, c.Y), true));
            fig.Segments.Add(new BezierSegment(
                new Point(c.X + size * 0.15, c.Y + size * 0.15),
                new Point(c.X + size * 0.15, c.Y + size * 0.15),
                new Point(c.X, c.Y + size), true));
            fig.Segments.Add(new BezierSegment(
                new Point(c.X - size * 0.15, c.Y + size * 0.15),
                new Point(c.X - size * 0.15, c.Y + size * 0.15),
                new Point(c.X - size, c.Y), true));
            fig.Segments.Add(new BezierSegment(
                new Point(c.X - size * 0.15, c.Y - size * 0.15),
                new Point(c.X - size * 0.15, c.Y - size * 0.15),
                new Point(c.X, c.Y - size), true));
            fig.IsClosed = true;

            PathGeometry g = new PathGeometry();
            g.Figures.Add(fig);

            RadialGradientBrush starGlow = new RadialGradientBrush();
            starGlow.Center = c; starGlow.GradientOrigin = c;
            starGlow.RadiusX = size * 1.8; starGlow.RadiusY = size * 1.8;
            starGlow.GradientStops.Add(new GradientStop(Color.FromArgb(160, col.R, col.G, col.B), 0.2));
            starGlow.GradientStops.Add(new GradientStop(Color.FromArgb(0, col.R, col.G, col.B), 1.0));
            dc.DrawEllipse(starGlow, null, c, size * 1.8, size * 1.8);

            dc.DrawGeometry(Solid(col), new Pen(Solid(Colors.White), 1.2), g);
        }

        void DrawCenter(DrawingContext dc)
        {
            // subtle inner divider ring
            dc.DrawEllipse(null, new Pen(Solid(Color.FromArgb(0x2A, 0xA8, 0x55, 0xF7)), 1.5),
                Center, InnerRadius - 1, InnerRadius - 1);

            Geometry circle = new EllipseGeometry(Center, CenterRadius, CenterRadius);

            RadialGradientBrush cb = new RadialGradientBrush();
            cb.MappingMode = BrushMappingMode.Absolute;
            cb.Center = Center;
            cb.GradientOrigin = Center;
            cb.RadiusX = CenterRadius;
            cb.RadiusY = CenterRadius;
            cb.GradientStops.Add(new GradientStop(Color.FromArgb(245, 0x16, 0x0E, 0x24), 0));
            cb.GradientStops.Add(new GradientStop(Color.FromArgb(255, 0x08, 0x04, 0x12), 1.0));
            cb.Freeze();
            Color centerStrokeCol = Lerp(_currentAccent, _currentAccentBright, _centerHover);
            dc.DrawGeometry(cb, new Pen(Solid(centerStrokeCol), 2.2), circle);

            if (_group == null) return;

            bool back = _centerMode == "back";
            double chord = CenterRadius * 2 * 0.78;

            if (back)
            {
                // ---- back button: chevron + group name ----
                double ax = Center.X, ay = Center.Y - 4;
                double s2 = 1 + 0.12 * _centerHover;
                PathFigure af = new PathFigure();
                af.StartPoint = new Point(ax + 7 * s2, ay - 12 * s2);
                af.Segments.Add(new LineSegment(new Point(ax - 7 * s2, ay), true));
                af.Segments.Add(new LineSegment(new Point(ax + 7 * s2, ay + 12 * s2), true));
                PathGeometry ag = new PathGeometry();
                ag.Figures.Add(af);
                Pen apen = new Pen(Solid(Lerp(
                    Color.FromArgb(0xD8, 0xE6, 0xE7, 0xEC),
                    Color.FromArgb(255, _accentBright.R, _accentBright.G, _accentBright.B), _centerHover)), 3);
                apen.StartLineCap = PenLineCap.Round;
                apen.EndLineCap = PenLineCap.Round;
                apen.LineJoin = PenLineJoin.Round;
                if (apen.CanFreeze) apen.Freeze();
                dc.DrawGeometry(null, apen, ag);

                FormattedText bt = new FormattedText("Back",
                    CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                    _typeFace, 11 * FontScale, Solid(Color.FromArgb(0xC8, 0xE6, 0xE7, 0xEC)), _ppd);
                bt.TextAlignment = TextAlignment.Center;
                dc.DrawText(bt, new Point(ax - bt.Width * 0.5, ay + 18));
            }
            else
            {
                DrawCinematicStar(dc, Center, 26 + 3 * _centerHover, _currentAccentBright);
            }
        }

        void DrawFooter(DrawingContext dc, int n)
        {
            double y = Center.Y + _outer + 22;

            if (_pageCount > 1)
            {
                double gap = 15;
                double x0 = Center.X - (_pageCount - 1) * gap * 0.5;
                for (int i = 0; i < _pageCount; i++)
                {
                    Brush dot = i == _page ? Solid(Color.FromArgb(0xE6, _accent.R, _accent.G, _accent.B))
                                           : Solid(Color.FromArgb(0x46, 0xFF, 0xFF, 0xFF));
                    // active dot is a bit bigger
                    double r = i == _page ? 3.4 : 2.4;
                    dc.DrawEllipse(dot, null, new Point(x0 + i * gap, y), r, r);
                }
            }

            string hint = _pageCount > 1
                ? "Tab = collections \u00B7 Scroll = pages \u00B7 S = spin \u00B7 Right-click = pin \u00B7 Esc"
                : "Tab = collections \u00B7 S = spin \u00B7 Right-click = pin \u00B7 Esc to exit";
            if (_centerMode == "back") hint = hint.Replace("Esc to exit", "Center = back \u00B7 Esc");
            var ft = new FormattedText(hint, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                _typeFaceSmall, 10.5 * FontScale, Solid(Color.FromArgb(0x7A, 0xFF, 0xFF, 0xFF)), _ppd);
            ft.MaxTextWidth = Math.Max(320, ActualWidth - 40);
            ft.TextAlignment = TextAlignment.Center;
            dc.DrawText(ft, new Point(Center.X - ft.MaxTextWidth * 0.5, y + 10));
        }

        /// <summary>Steam playtime formatted as hours.</summary>
        static string HoursText(double minutes)
        {
            double h = minutes / 60.0;
            if (h >= 10) return h.ToString("0") + " h";
            return h.ToString("0.#") + " h";
        }

        /// <summary>Living covers: artwork of the hovered game fills the centre
        /// with a slow Ken Burns drift + a scrim so the label stays readable.</summary>
        void DrawCenterArt(DrawingContext dc)
        {
            if (_art == null || _targetHover < 0 || _targetHover != _artFor) return;
            int n = _items == null ? 0 : _items.Count;
            if (n == 0 || _targetHover >= n) return;

            double chord = CenterRadius * 2 * 0.78;

            Geometry artClip = new EllipseGeometry(Center, CenterRadius - 1.4, CenterRadius - 1.4);
            if (artClip.CanFreeze) artClip.Freeze();
            dc.PushClip(artClip);
            double kb = 1.0 + 0.05 * Math.Sin(_frame / 120.0);   // slow zoom drift
            double iw = _art.Width <= 0 ? 2 : _art.Width;
            double ih = _art.Height <= 0 ? 2 : _art.Height;
            double cover = Math.Max(CenterRadius * 2 / iw, CenterRadius * 2 / ih) * kb;
            Rect ar = new Rect(Center.X - iw * cover * 0.5, Center.Y - ih * cover * 0.5,
                iw * cover, ih * cover);
            dc.DrawImage(_art, ar);

            // vertical scrim toward the lower arc so the label stays readable
            LinearGradientBrush scrim = new LinearGradientBrush();
            scrim.StartPoint = new Point(0, 0);
            scrim.EndPoint = new Point(0, 1);
            scrim.GradientStops.Add(new GradientStop(Color.FromArgb(0, 8, 9, 14), 0.42));
            scrim.GradientStops.Add(new GradientStop(Color.FromArgb(200, 8, 9, 14), 1));
            scrim.Freeze();
            dc.DrawEllipse(scrim, null, Center, CenterRadius, CenterRadius);
            dc.Pop(); // clip

            // hovered game's name pinned to the lower arc of the circle
            FormattedText hl = new FormattedText(_items[_targetHover].Label,
                CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                _typeFace, 10 * FontScale, Solid(Color.FromArgb(0xF2, 255, 255, 255)), _ppd);
            hl.MaxTextWidth = chord;
            hl.Trimming = TextTrimming.CharacterEllipsis;
            hl.TextAlignment = TextAlignment.Center;
            double ly = Center.Y + CenterRadius * 0.64;
            dc.DrawText(hl, new Point(Center.X - chord * 0.5, ly - hl.Height * 0.5));
        }

        /// <summary>Kick off the info-card fade for the hovered slice.</summary>
        void DrawInfoCard(DrawingContext dc, int n)
        {
            if (_infoT < 0.02 || _targetHover < 0 || _targetHover >= n || _items == null) return;
            double t = EaseOutCubic(_infoT);
            ItemConfig it = _items[_targetHover];
            if (it == null) return;

            string desc = it.Desc;
            if (desc != null)
            {
                desc = desc.Trim();
                if (desc.Length > 240) desc = desc.Substring(0, 240) + "\u2026";
            }

            // meta line: playtime · year · universe
            string meta = "";
            double mins = Config.MinutesFor(it.Label);
            if (mins > 0) meta = HoursText(mins) + "  \u00B7  ";
            if (!string.IsNullOrEmpty(it.Date) && it.Date.Length >= 4 && char.IsDigit(it.Date[0]))
            {
                string year = it.Date.Substring(0, 4);
                if (meta.Length == 0) meta = "";
                meta += year;
            }
            else if (mins > 0) meta = meta.TrimEnd(' ', '\u00B7', ' ');

            dc.PushOpacity(t);
            try
            {
                double w = Math.Min(450, Math.Max(240, ActualWidth - 80));
                double x = Center.X - w * 0.5;
                double y = Center.Y + _outer + 44 + 8 * (1 - t);
                double lineH = 13.5 * FontScale;
                double descLines = string.IsNullOrEmpty(desc) ? 0 : 2;
                double pad = 12;
                double cardH = pad + 19 * FontScale
                    + (descLines > 0 ? descLines * lineH + 6 : 0)
                    + (meta.Length > 0 ? 15 * FontScale + 4 : 0) + pad - 4;

                Rect card = new Rect(x, y, w, cardH);
                dc.DrawRoundedRectangle(
                    Solid(Color.FromArgb(232, 10, 11, 16)), 
                    new Pen(Solid(Color.FromArgb(90, _accent.R, _accent.G, _accent.B)), 1.2),
                    card, 12, 12);

                // title
                FormattedText title = new FormattedText(it.Label,
                    CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                    _typeFace, 13.5 * FontScale, Solid(Colors.White), _ppd);
                title.MaxTextWidth = w - pad * 2 - (string.IsNullOrEmpty(it.Universe) ? 0 : 74);
                title.Trimming = TextTrimming.CharacterEllipsis;
                dc.DrawText(title, new Point(x + pad, y + pad - 3));

                // universe chip (top-right)
                if (!string.IsNullOrEmpty(it.Universe))
                {
                    FormattedText ut = new FormattedText("\u2726 " + it.Universe,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        _typeFaceSmall, 8.5 * FontScale,
                        Solid(Color.FromArgb(235, _accentBright.R, _accentBright.G, _accentBright.B)), _ppd);
                    double uw = ut.Width + 12;
                    double uy = y + pad - 5;
                    dc.DrawRoundedRectangle(
                        Solid(Color.FromArgb(60, _accent.R, _accent.G, _accent.B)),
                        new Pen(Solid(Color.FromArgb(120, _accentBright.R, _accentBright.G, _accentBright.B)), 1),
                        new Rect(x + w - pad - uw, uy, uw, 17), 8.5, 8.5);
                    dc.DrawText(ut, new Point(x + w - pad - uw + 6, uy));
                }

                double cy2 = y + pad + 19 * FontScale - 2;
                if (descLines > 0)
                {
                    FormattedText dt = new FormattedText(desc,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        _typeFaceSmall, 10.5 * FontScale,
                        Solid(Color.FromArgb(0xC8, 0xC9, 0xCC, 0xD4)), _ppd);
                    dt.MaxTextWidth = w - pad * 2;
                    dt.MaxTextHeight = descLines * lineH + 2;
                    dt.Trimming = TextTrimming.CharacterEllipsis;
                    dc.DrawText(dt, new Point(x + pad, cy2));
                    cy2 += descLines * lineH + 5;
                }
                if (meta.Length > 0)
                {
                    FormattedText mt = new FormattedText(meta,
                        CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        _typeFaceSmall, 10 * FontScale,
                        Solid(Color.FromArgb(230, _accentBright.R, _accentBright.G, _accentBright.B)), _ppd);
                    dc.DrawText(mt, new Point(x + pad, cy2));
                }
            }
            finally { dc.Pop(); }
        }

        /// <summary>Steam playtime as a pill "above the franchise slice", also
        /// shown for pop-out children when the cursor is on one.</summary>
        void DrawPlaytimeWedge(DrawingContext dc, int n)
        {
            if (_closing || _frCount == null || n == 0) return;

            string label = null;
            double angle = 0;
            double t = 0;

            if (_subPT >= 0 && _subPT < n && _subIC >= 0 &&
                _items[_subPT].Franchise != null && _subIC < _items[_subPT].Franchise.Count &&
                _frCount[_subPT] > 0)
            {
                label = _items[_subPT].Franchise[_subIC].Label;
                double fan = FanSpan(_frCount[_subPT]);
                angle = FanChildAngle(SliceCenterAngle(_subPT), fan, _frCount[_subPT], _subIC);
                t = Math.Max(_subA, Math.Min(1, _hoverA[_subPT]));
            }
            else if (_targetHover >= 0 && _targetHover < n && _frCount[_targetHover] > 0)
            {
                label = _items[_targetHover].Label;
                angle = SliceCenterAngle(_targetHover);
                t = _hoverA[_targetHover];
            }
            if (string.IsNullOrEmpty(label) || t < 0.05) return;

            double mins = Config.MinutesFor(label);
            if (mins <= 0) return;

            double a = angle * Math.PI / 180.0;
            double radius = _outer + 88;
            Point c = new Point(Center.X + radius * Math.Cos(a), Center.Y + radius * Math.Sin(a));
            double pw = 54, ph = 17;
            Rect pillR = new Rect(c.X - pw * 0.5, c.Y - ph * 0.5, pw, ph);

            dc.PushOpacity(Math.Min(1, t * 1.4));
            try
            {
                Geometry pill = RoundedRect(pillR, ph * 0.5);
                dc.DrawGeometry(
                    Solid(Color.FromArgb(215, _accent.R, _accent.G, _accent.B)),
                    new Pen(Solid(Color.FromArgb(235, _accentBright.R, _accentBright.G, _accentBright.B)), 1.2),
                    pill);
                FormattedText ft = new FormattedText(HoursText(mins),
                    CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                    _typeFace, 10 * FontScale, Solid(Colors.White), _ppd);
                ft.TextAlignment = TextAlignment.Center;
                dc.DrawText(ft, new Point(c.X - ft.Width * 0.5, c.Y - ft.Height * 0.5));
            }
            finally { dc.Pop(); }
        }

        /// <summary>Franchises as constellations: thin star lines from the
        /// series anchor out to each pop-out "planet", twinkling stars.</summary>
        void DrawConstellations(DrawingContext dc, int n)
        {
            if (_frCount == null) return;
            double mid = (InnerRadius + _outer) * 0.5;
            for (int i = 0; i < n && i < _frCount.Length; i++)
            {
                int m = _frCount[i];
                if (m == 0 || _items[i].Franchise == null) continue;
                double h = _hoverA[i];
                if (h < 0.04) continue;
                double parentAngle = SliceCenterAngle(i);
                Point from = Polar(Center, mid, parentAngle);
                double tIdx = EaseOutCubic(Clamp(h, 0, 1));
                double r0 = _outer - 4 + 10 * tIdx;
                double r1 = _outer + 6 + 50 * tIdx;
                double midR = (r0 + r1) * 0.5;
                double fan = FanSpan(m);

                for (int j = 0; j < m; j++)
                {
                    double tj = EaseOutCubic(Clamp(h * 1.25 - j * 0.08, 0, 1));
                    if (tj <= 0.02) continue;
                    double a = FanChildAngle(parentAngle, fan, m, j);
                    Point to = Polar(Center, midR, a);
                    bool lit = _subA > 0.03 && _subPC == i && _subIC == j;
                    byte alpha = (byte)Math.Min(220, 66 * tj * (lit ? 2.4 : 1));
                    Pen linePen = new Pen(Solid(Color.FromArgb(alpha,
                        _accentBright.R, _accentBright.G, _accentBright.B)), 1.1);
                    if (linePen.CanFreeze) linePen.Freeze();
                    dc.DrawLine(linePen, from, to);

                    // twinkling "planet" star at the pop-out anchor
                    double tw = 1.2 + 0.9 * Math.Sin(_frame / 9.0 + j * 1.7);
                    dc.DrawEllipse(Solid(Color.FromArgb(
                        (byte)(195 * tj), _accentBright.R, _accentBright.G, _accentBright.B)),
                        null, to, Math.Max(0.6, tw), Math.Max(0.6, tw));
                    dc.DrawEllipse(Solid(Color.FromArgb((byte)(230 * tj), 255, 255, 255)),
                        null, to, 1, 1);
                }

                // system star in the parent slice
                double glowR = 3.4 + 2.2 * h;
                dc.DrawEllipse(Solid(Color.FromArgb((byte)(120 * h),
                    _accentBright.R, _accentBright.G, _accentBright.B)), null, from, glowR, glowR);
                dc.DrawEllipse(Solid(Color.FromArgb((byte)(255 * h), 255, 255, 255)),
                    null, from, 1.7, 1.7);
            }
        }

        /// <summary>Multiverse: dashed links between same-universe primaries.</summary>
        void DrawUniverseLinks(DrawingContext dc, int n)
        {
            if (_items == null) return;
            // radius outside the centre circle so the links stay visible
            double mid = Math.Max(InnerRadius + 34, _outer * 0.72);
            for (int i = 0; i < n; i++)
            {
                string ui = _items[i].Universe;
                if (string.IsNullOrEmpty(ui)) continue;
                for (int j = i + 1; j < n; j++)
                {
                    if (string.IsNullOrEmpty(_items[j].Universe) || _items[j].Universe != ui) continue;
                    Point a = Polar(Center, mid, SliceCenterAngle(i));
                    Point b = Polar(Center, mid, SliceCenterAngle(j));
                    int alpha = 52 + (int)(16 * Math.Sin(_frame / 19.0 + i));
                    Pen p = new Pen(Solid(Color.FromArgb((byte)alpha,
                        _accentBright.R, _accentBright.G, _accentBright.B)), 1.2);
                    p.DashStyle = DashStyles.Dash;
                    if (p.CanFreeze) p.Freeze();
                    dc.DrawLine(p, a, b);
                    Color dot = Color.FromArgb(190, _accentBright.R, _accentBright.G, _accentBright.B);
                    dc.DrawEllipse(Solid(dot), null, a, 2, 2);
                    dc.DrawEllipse(Solid(dot), null, b, 2, 2);
                }
            }
        }

        void DrawListening(DrawingContext dc)
        {
            if (!_listening) return;
            double pulse = 0.5 + 0.5 * Math.Sin(_frame / 3.5);
            double R = CenterRadius + 6 + 3 * pulse;
            Pen p = new Pen(Solid(Color.FromArgb(
                (byte)(110 + 110 * pulse), _accentBright.R, _accentBright.G, _accentBright.B)), 2.6);
            if (p.CanFreeze) p.Freeze();
            dc.DrawEllipse(null, p, Center, R, R);

            FormattedText ft = new FormattedText("Listening\u2026",
                CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                _typeFace, 11 * FontScale, Solid(Colors.White), _ppd);
            ft.TextAlignment = TextAlignment.Center;
            double ty = Center.Y - CenterRadius - 30;
            dc.DrawRoundedRectangle(Solid(Color.FromArgb(190, 10, 11, 16)), null,
                new Rect(Center.X - ft.Width * 0.5 - 9, ty - 4, ft.Width + 18, ft.Height + 8), 10, 10);
            dc.DrawText(ft, new Point(Center.X - ft.Width * 0.5, ty));
        }

        protected override void OnDpiChanged(DpiScale oldDpi, DpiScale newDpi)
        {
            _ppd = newDpi.PixelsPerDip;
            base.OnDpiChanged(oldDpi, newDpi);
        }
    }
}

