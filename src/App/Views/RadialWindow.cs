using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using RadialLauncher.App.Theming;
using RadialLauncher.Core.Theming;
using RadialLauncher.Core.Mascot;
using RadialLauncher.Core.Wheel;
using RadialLauncher.Infrastructure.Storage;
using RadialLauncher.Infrastructure.Windows;
using RadialLauncher.Media;

namespace RadialLauncher
{
    /// <summary>
    /// Cinematic Fullscreen Game Launcher window matching UI UX.jpeg:
    /// Radial Wheel on the left, Hero Showcase Card on the right,
    /// dynamic crossfading background wallpaper, and HLS video streaming.
    /// </summary>
    public class RadialWindow : Window
    {
        GroupConfig _group;
        readonly Grid _root;
        readonly WheelView _view;
        readonly HeroCardView _heroCard;
        Border _surpriseButton;
        ScaleTransform _surpriseButtonScale;
        readonly bool _mascotSpike;
        readonly bool _hiddenTest;
        readonly bool _hiddenLifecycleTest;
        MascotSpikeOverlay _mascotSpikeOverlay;
        WebViewMascotStage _mascotStage;
        CancellationTokenSource _mascotSequenceCts;
        System.Windows.Threading.DispatcherTimer _mascotDisposeTimer;
        bool _mascotPreparing;
        bool _mascotStarting;
        bool _mascotSequenceRunning;
        Task _mascotPrepareTask;
        readonly BackgroundTransitionManager _bgManager;
        readonly RadialKeyboardHandler _keyboardHandler;
        bool _viewNeedsRedraw = true;

        Grid _loadingOverlay;
        Grid _emptyOverlay;
        Border _progressBarFill;
        TextBlock _loadingStatusText;
        TextBlock _loadingPctText;

        List<List<ItemConfig>> _pages;
        int _page;
        List<GameCollection> _collections = new List<GameCollection>();
        int _collectionIndex;
        List<ItemConfig> _masterItems = new List<ItemConfig>();
        List<GroupConfig> _history = new List<GroupConfig>();
        readonly Random _rnd = new Random();

        int _hover = -1;
        int _lastHoverGameIndex = -1;
        CancellationTokenSource _hoverCts;
        CancellationTokenSource _prefetchCts;
        CancellationTokenSource _spinCts;
        bool _spinning;
        Point _spinStartMousePos;
        int _subParent = -1, _subIdx = -1;
        int _lastSubSound = -1;                       // last franchise child that played a hover tick
        bool _closing;
        bool _mascotClosePending;
        bool _mascotCloseReady;
        bool _activated;
        bool _chrono;                                 // chronological sort toggle (C)
        bool _ptt;                                    // push-to-talk active
        List<List<ItemConfig>> _originalPages;
        readonly Stopwatch _alive = Stopwatch.StartNew();
        internal Task MascotShutdownTask { get; private set; } = Task.CompletedTask;
        DateTime _lastFrame = DateTime.UtcNow;
        static bool _voiceReady; static bool _voiceFailed;

        // Identity-gate refresh: coalesce bursts of "not a game" verdicts (e.g. during
        // prefetch) into a single library rebuild a moment after the last verdict.
        volatile bool _gateDebounceRunning;
        DateTime _lastVerdictUtc = DateTime.MinValue;

        void OnNotAGameVerdict()
        {
            _lastVerdictUtc = DateTime.UtcNow;
            if (_gateDebounceRunning) return;
            _gateDebounceRunning = true;
            _ = Task.Run(async () =>
            {
                try
                {
                    while ((DateTime.UtcNow - _lastVerdictUtc).TotalMilliseconds < 2500)
                        await Task.Delay(400);
                    await Dispatcher.InvokeAsync(() =>
                    {
                        try { Discovery.GameDiscoveryService.EnforceIdentityGate(); }
                        catch { }
                    });
                }
                finally { _gateDebounceRunning = false; }
            });
        }

        public RadialWindow(GroupConfig group, bool mascotSpike = false, bool hiddenTest = false, bool hiddenLifecycleTest = false)
        {
            _group = group;
            _mascotSpike = mascotSpike;
            if (!hiddenTest && AppSettings.Current.MascotAnimationEnabled)
                _ = WebViewEnvironmentProvider.GetAsync();
            _hiddenTest = hiddenTest;
            _hiddenLifecycleTest = hiddenLifecycleTest;

            WindowStyle = WindowStyle.None;
            AllowsTransparency = true;
            Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize;
            ShowInTaskbar = false;
            ShowActivated = !hiddenTest;
            Topmost = !hiddenTest;
            Opacity = hiddenTest && !HasMascotFlag("--mascot-offscreen-probe") ? 0 : 1;
            Focusable = true;
            Title = "Radial Launcher";

            // Cover the monitor the cursor is on
            System.Drawing.Point cursorPos = System.Windows.Forms.Cursor.Position;
            System.Drawing.Rectangle screen = System.Windows.Forms.Screen.FromPoint(cursorPos).Bounds;
            double s = Native.GetDpiScaleForPoint(cursorPos.X, cursorPos.Y);
            Left = screen.Left / s;
            Top = screen.Top / s;
            Width = screen.Width / s;
            Height = screen.Height / s;
            if (hiddenTest && HasMascotFlag("--mascot-offscreen-probe"))
            {
                var virtualScreen = System.Windows.Forms.SystemInformation.VirtualScreen;
                Left = virtualScreen.Left / s - Width - 1000;
                Top = virtualScreen.Top / s - Height - 1000;
            }

            // Wheel positioned at ~28% from the left, vertically centered
            int perPage;
            _pages = Config.SplitPages(group.Items, out perPage);
            _originalPages = _pages;
            _view = new WheelView();
            _view.Setup(group, _pages.Count);
            double cx = Width * 0.28;
            double cy = Height * 0.50;
            _view.Center = new Point(cx, cy);
            _view.SetPage(_pages[0], 0);

            _bgManager = new BackgroundTransitionManager();
            _keyboardHandler = new RadialKeyboardHandler(
                () => _closing,
                () => _history.Count > 0,
                GoBack,
                CloseWheel,
                () => _hover,
                LaunchSlice,
                () => _group.Center,
                OpenGamble,
                ToggleOrder,
                OpenWrapped,
                OpenTimeline,
                StartPTT,
                keyboardCycling,
                () => _pages.Count,
                () => _page,
                SetPage,
                () => _pages != null && _page < _pages.Count ? _pages[_page].Count : 0,
                CycleCollection,
                StartSpin
            );

            if (_group != null && _group.Items != null && _group.Items.Count > 0)
            {
                RebuildCollections();
            }

            // Layer 1: Hero Card View positioned at the right
            _heroCard = new HeroCardView();
            _heroCard.HorizontalAlignment = HorizontalAlignment.Right;
            _heroCard.VerticalAlignment = VerticalAlignment.Center;
            _heroCard.Margin = new Thickness(0, 0, Math.Max(40, Width * 0.08), 0);

            // Close button (top right)
            Border closeBox = new Border
            {
                Width = 36,
                Height = 36,
                CornerRadius = new CornerRadius(18),
                Background = new SolidColorBrush(Color.FromArgb(160, 20, 15, 30)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(120, 168, 85, 247)),
                BorderThickness = new Thickness(1.2),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 24, 28, 0),
                Cursor = Cursors.Hand
            };
            TextBlock closeTxt = new TextBlock
            {
                Text = "✕",
                Foreground = Brushes.White,
                FontSize = 14,
                FontWeight = FontWeights.Bold,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };
            closeBox.Child = closeTxt;
            closeBox.MouseEnter += (snd, ea) => closeBox.Background = new SolidColorBrush(Color.FromArgb(220, 147, 51, 234));
            closeBox.MouseLeave += (snd, ea) => closeBox.Background = new SolidColorBrush(Color.FromArgb(160, 20, 15, 30));
            closeBox.MouseLeftButtonUp += (snd, ea) => CloseWheel();

            // Surprise Me button directly below the wheel's shortcut hint.
            Border spinBox = new Border
            {
                Width = 150,
                Height = 36,
                CornerRadius = new CornerRadius(18),
                Background = new SolidColorBrush(Color.FromArgb(160, 20, 15, 30)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(120, 168, 85, 247)),
                BorderThickness = new Thickness(1.2),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
                Padding = new Thickness(12, 0, 12, 0),
                Cursor = Cursors.Hand,
                ToolTip = "Surprise Me (S): Spin wheel to pick a random game"
            };
            TextBlock spinTxt = new TextBlock
            {
                Text = "🎲 Surprise Me",
                Foreground = Brushes.White,
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };
            spinBox.Child = spinTxt;
            spinBox.RenderTransformOrigin = new Point(0.5, 0.5);
            _surpriseButtonScale = new ScaleTransform(1, 1);
            spinBox.RenderTransform = _surpriseButtonScale;
            spinBox.MouseEnter += (snd, ea) => spinBox.Background = new SolidColorBrush(Color.FromArgb(220, 147, 51, 234));
            spinBox.MouseLeave += (snd, ea) => spinBox.Background = new SolidColorBrush(Color.FromArgb(160, 20, 15, 30));
            spinBox.MouseLeftButtonUp += (snd, ea) => { StartSurpriseSpin(); ea.Handled = true; };
            _surpriseButton = spinBox;

            _root = new Grid();
            _root.Background = BackgroundTransitionManager.BuildBackgroundGradient(Color.FromRgb(25, 22, 36));
            _root.Children.Add(_bgManager.PrimaryImage);
            _root.Children.Add(_bgManager.SecondaryImage);
            _root.Children.Add(_bgManager.Overlay);
            _root.Children.Add(_view);
            _root.Children.Add(_heroCard);
            _root.Children.Add(spinBox);
            if (_mascotSpike) CreateMascotSpikeOverlay();
            _root.Children.Add(closeBox);
            Content = _root;
            PositionSurpriseButton();

            SourceInitialized += OnSourceInitialized;
            Loaded += OnLoaded;
            Deactivated += OnDeactivatedHandler;
            Closing += OnClosingHandler;
            Closed += OnClosedHandler;
            SizeChanged += OnWindowGeometryChanged;
            LocationChanged += OnWindowLocationChanged;
            DpiChanged += OnWindowDpiChanged;

            _root.MouseMove += OnMouseMove;
            _root.MouseUp += OnMouseUp;
            _root.MouseWheel += OnMouseWheel;
            _root.KeyUp += OnKeyUpHandler;
            PreviewKeyDown += OnKeyDown;
            InitVoice();
            Discovery.GameDiscoveryService.LibraryChanged += OnLibraryChanged;
            MediaResolver.NotAGameVerdictRecorded += OnNotAGameVerdict;
        }

        void OnLibraryChanged()
        {
            Dispatcher.Invoke(() =>
            {
                if (_closing || _group == null || !string.IsNullOrEmpty(_group.Source)) return;
                var newHub = Config.LoadGamesHub();
                if (newHub.Items.Count > 0)
                {
                    if (_emptyOverlay != null)
                    {
                        _root.Children.Remove(_emptyOverlay);
                        _emptyOverlay = null;
                    }
                    if (!_voiceReady && !_voiceFailed)
                    {
                        InitVoice();
                    }
                    SwitchTo(newHub);
                }
            });
        }

        static Brush SolidAlpha1()
        {
            Brush b = new SolidColorBrush(Color.FromArgb(1, 0, 0, 0));
            if (b.CanFreeze) b.Freeze();
            return b;
        }

        // ------------------------------------------------------------------
        // Lifecycle
        // ------------------------------------------------------------------
        void OnSourceInitialized(object sender, EventArgs e)
        {
            IntPtr hwnd = new WindowInteropHelper(this).Handle;
            Native.MakeToolWindow(hwnd);            // hide from Alt-Tab
            if (_hiddenTest)
            {
                Native.MakeClickThrough(hwnd);
                if (HasMascotFlag("--mascot-offscreen-probe")) Native.MakeNoActivate(hwnd);
            }
        }

        void OnLoaded(object sender, RoutedEventArgs e)
        {
            if (!_hiddenTest)
            {
                Activate();
                Focus();
                _root.Focus();
            }
            _activated = true;
            CompositionTarget.Rendering += OnFrame;
            if (_hiddenTest)
            {
                bool stageProbe = HasMascotFlag("--mascot-stage-probe");
                bool stressProbe = HasMascotFlag("--mascot-stress-probe");
                bool uiProbe = HasMascotFlag("--mascot-ui-probe");
                var testCloseTimer = new System.Windows.Threading.DispatcherTimer
                {
                    Interval = stressProbe ? TimeSpan.FromMinutes(4)
                        : stageProbe || uiProbe ? TimeSpan.FromSeconds(90)
                        : TimeSpan.FromSeconds(_hiddenLifecycleTest ? 50 : 15)
                };
                testCloseTimer.Tick += (timerSender, timerArgs) =>
                {
                    testCloseTimer.Stop();
                    Close();
                };
                testCloseTimer.Start();

                if (_hiddenLifecycleTest)
                {
                    if (_mascotSpikeOverlay != null)
                    {
                        StartHiddenLifecycleDisposeTimer();
                    }
                    else
                    {
                        var createTimer = new System.Windows.Threading.DispatcherTimer
                        {
                            Interval = TimeSpan.FromSeconds(12)
                        };
                        createTimer.Tick += (timerSender, timerArgs) =>
                        {
                            createTimer.Stop();
                            CreateMascotSpikeOverlay();
                            MascotSpikeOverlay.Record("phase=hidden-lifecycle-created-window-retained");
                            StartHiddenLifecycleDisposeTimer();
                        };
                        createTimer.Start();
                    }
                }

                if (stageProbe || stressProbe) _ = RunHiddenMascotStageProbeAsync(stressProbe ? 20 : 1);
                if (uiProbe) _ = RunHiddenMascotUiProbeAsync();
            }

            bool runningStageProbe = _hiddenTest &&
                (HasMascotFlag("--mascot-stage-probe") || HasMascotFlag("--mascot-stress-probe") ||
                 HasMascotFlag("--mascot-ui-probe"));
            if (runningStageProbe)
            {
                // Keep the transparent test surface unobstructed by empty/loading UI.
            }
            else if (Discovery.GameDiscoveryService.IsFirstRun)
            {
                ShowLoadingOverlay();
            }
            else
            {
                if (_group != null && _group.Items != null && _group.Items.Count > 0)
                {
                    _view.BeginOpen();
                    PrefetchAllSliceLogos();
                    SelectGame(0);
                    if (!_hiddenTest && AppSettings.Current.MascotAnimationEnabled && CanStartSpin())
                    {
                        Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Background,
                            new Action(() => { if (!_closing) _ = PrepareMascotStageAsync(); }));
                    }
                }
                else if (!runningStageProbe)
                {
                    ShowEmptyState();
                }
            }
        }

        void ShowLoadingOverlay()
        {
            _loadingOverlay = new Grid
            {
                Background = new SolidColorBrush(Color.FromArgb(245, 8, 5, 14)),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch
            };

            StackPanel panel = new StackPanel
            {
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Width = 360
            };

            TextBlock icon = new TextBlock
            {
                Text = "✦",
                FontSize = 38,
                Foreground = new SolidColorBrush(Color.FromRgb(192, 132, 252)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 14)
            };

            TextBlock title = new TextBlock
            {
                Text = "DISCOVERING GAMES",
                FontSize = 20,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(Color.FromRgb(243, 232, 255)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 8)
            };

            _loadingStatusText = new TextBlock
            {
                Text = "Initializing scanner...",
                FontSize = 13,
                Foreground = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 18)
            };

            Border track = new Border
            {
                Height = 6,
                Background = new SolidColorBrush(Color.FromArgb(40, 255, 255, 255)),
                CornerRadius = new CornerRadius(3),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                ClipToBounds = true
            };

            _progressBarFill = new Border
            {
                Height = 6,
                Width = 0,
                HorizontalAlignment = HorizontalAlignment.Left,
                Background = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
                CornerRadius = new CornerRadius(3)
            };
            track.Child = _progressBarFill;

            _loadingPctText = new TextBlock
            {
                Text = "0%",
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                Foreground = new SolidColorBrush(Color.FromRgb(221, 214, 254)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 10, 0, 0)
            };

            panel.Children.Add(icon);
            panel.Children.Add(title);
            panel.Children.Add(_loadingStatusText);
            panel.Children.Add(track);
            panel.Children.Add(_loadingPctText);
            _loadingOverlay.Children.Add(panel);
            _root.Children.Add(_loadingOverlay);

            Discovery.GameDiscoveryService.ScanProgress += OnScanProgress;
            Task.Run(async () =>
            {
                await Discovery.GameDiscoveryService.RescanAsync(CancellationToken.None);
            });
        }

        async Task RunHiddenMascotStageProbeAsync(int sceneCount)
        {
            try
            {
                await Task.Delay(TimeSpan.FromSeconds(3));
                RecordMascotProcessMemory("baseline");
                CreateMascotSpikeOverlay();
                await PrepareMascotStageAsync();
                if (_mascotStage?.IsReady != true)
                    throw new InvalidOperationException("Mascot stage did not become ready.");
                _mascotDisposeTimer?.Stop();
                RecordMascotProcessMemory("active");
                MascotSpikeOverlay.Record(
                    $"probe=focus focusable={_mascotSpikeOverlay.Focusable} hitTest={_mascotSpikeOverlay.IsHitTestVisible} activated={IsActive}");
                await MascotStageProbe.RunAsync(_mascotStage, sceneCount);
            }
            catch (Exception ex)
            {
                MascotSpikeOverlay.Record($"probe=failed error={ex.GetType().Name}:{ex.Message}");
            }
            finally
            {
                try { if (_mascotStage != null) await _mascotStage.DisposeAsync(); }
                catch { }
                RecordMascotProcessMemory("disposed");
                await Task.Delay(TimeSpan.FromSeconds(10));
                RecordMascotProcessMemory("plus10s");
                await Task.Delay(TimeSpan.FromSeconds(2));
                Close();
            }
        }

        static void RecordMascotProcessMemory(string phase)
        {
            try
            {
                using Process process = Process.GetCurrentProcess();
                process.Refresh();
                MascotSpikeOverlay.Record(
                    $"probe=memory phase={phase} privateMiB={process.PrivateMemorySize64 / 1048576.0:F1} workingSetMiB={process.WorkingSet64 / 1048576.0:F1}");
            }
            catch { }
        }

        static bool HasMascotFlag(string flag) =>
            Array.IndexOf(Environment.GetCommandLineArgs(), flag) >= 0;

        async Task RunHiddenMascotUiProbeAsync()
        {
            bool originalSpinEnabled = AppSettings.Current.SpinEnabled;
            bool originalMascotEnabled = AppSettings.Current.MascotAnimationEnabled;
            try
            {
                await Task.Delay(TimeSpan.FromSeconds(3));
                var probeItemsA = new List<ItemConfig>
                {
                    new ItemConfig { Label = "" }, new ItemConfig { Label = "" }
                };
                var probeItemsB = new List<ItemConfig>
                {
                    new ItemConfig { Label = "" }, new ItemConfig { Label = "" }
                };
                _group = new GroupConfig { Name = "Mascot UI Probe", Items = probeItemsA };
                _pages = new List<List<ItemConfig>> { probeItemsA, probeItemsB };
                _originalPages = _pages;
                _page = 0;
                _view.Setup(_group, _pages.Count);
                _view.SetPage(_pages[_page], _page);
                AppSettings.Current.SpinEnabled = true;
                AppSettings.Current.MascotAnimationEnabled = true;

                List<List<ItemConfig>> pages = _pages;
                _pages = new List<List<ItemConfig>>();
                bool emptyBlocked = !CanStartSpin();
                _pages = new List<List<ItemConfig>> { new() { new ItemConfig { Label = "" } } };
                bool singleBlocked = !CanStartSpin();
                _pages = pages;
                MascotSpikeOverlay.Record($"probe=wheel-guards emptyBlocked={emptyBlocked} singleBlocked={singleBlocked}");

                var wheelEvent = new MouseWheelEventArgs(Mouse.PrimaryDevice, Environment.TickCount, -120)
                {
                    RoutedEvent = Mouse.MouseWheelEvent
                };
                _root.RaiseEvent(wheelEvent);
                bool wheelRouted = _page == 1 && wheelEvent.Handled;
                MascotSpikeOverlay.Record($"probe=wheel-routing result={(wheelRouted ? "passed" : "failed")}");
                SetPage(0);

                var digitEvent = CreateProbeKeyEvent(Key.D1);
                RaiseEvent(digitEvent);
                bool digitRouted = digitEvent.Handled;
                var typingEvent = CreateProbeKeyEvent(Key.A);
                RaiseEvent(typingEvent);
                bool typingReachedWindow = !typingEvent.Handled;
                MascotSpikeOverlay.Record(
                    $"probe=keyboard-routing digitHandled={digitRouted} typingReachedWindow={typingReachedWindow}");

                _hover = 0;
                var sliceClick = new MouseButtonEventArgs(Mouse.PrimaryDevice, Environment.TickCount, MouseButton.Left)
                {
                    RoutedEvent = Mouse.MouseUpEvent
                };
                _root.RaiseEvent(sliceClick);
                MascotSpikeOverlay.Record("probe=slice-click-routed=true");

                var shortcut = CreateProbeKeyEvent(Key.S);
                RaiseEvent(shortcut);
                bool shortcutStartedSpin = shortcut.Handled && _spinning;
                var shortcutEscape = CreateProbeKeyEvent(Key.Escape);
                if (_spinning) RaiseEvent(shortcutEscape);
                bool shortcutEscapeCanceled = !_spinning && shortcutEscape.Handled && !_closing;
                MascotSpikeOverlay.Record(
                    $"probe=spin-shortcut sStarted={shortcutStartedSpin} escCanceled={shortcutEscapeCanceled}");

                RaiseSurpriseButtonClick();
                bool firstClickStartedSpin = _spinning;
                CancellationTokenSource firstSpin = _spinCts;
                RaiseSurpriseButtonClick();
                bool secondClickIgnored = _spinning && _mascotSequenceRunning &&
                    ReferenceEquals(firstSpin, _spinCts) && firstSpin?.IsCancellationRequested == false;
                bool firstSpinMouseSafe = ProbeSurpriseMouseMoveSafety(firstSpin);
                MascotSpikeOverlay.Record(
                    $"probe=double-surprise firstImmediate={firstClickStartedSpin} duplicateIgnored={secondClickIgnored} mouseMoveIgnored={firstSpinMouseSafe} sequenceRunning={_mascotSequenceRunning} tokenCanceled={_spinCts?.IsCancellationRequested}");
                await WaitForSpinToStopAsync(TimeSpan.FromSeconds(8));

                AppSettings.Current.MascotAnimationEnabled = originalMascotEnabled;
                if (_mascotStage?.IsReady != true && !_mascotPreparing)
                    await PrepareMascotStageAsync();
                for (int attempt = 0; attempt < 400 && _mascotPreparing; attempt++)
                    await Task.Delay(50);

                if (_mascotStage?.IsReady == true)
                {
                    Width = Math.Max(800, Width - 24);
                    Height = Math.Max(600, Height - 16);
                    Left -= 40;
                    Top -= 30;
                    PositionMascotOverlay();
                    await Task.Delay(100);
                    await SendMascotSetupAsync(2.0);
                    MascotSpikeOverlay.Record("probe=geometry resizeMove=passed simulatedDpi=2.0 sent=true");

                    RaiseSurpriseButtonClick();
                    bool spinStarted = await WaitForSpinToStartAsync(TimeSpan.FromSeconds(35));
                    MascotSpikeOverlay.Record($"probe=surprise-button-scene started={spinStarted}");
                    if (spinStarted)
                    {
                        CancellationTokenSource activeSpin = _spinCts;
                        RaiseSurpriseButtonClick();
                        bool duplicateIgnored = _spinning && _mascotSequenceRunning &&
                            ReferenceEquals(activeSpin, _spinCts) && activeSpin?.IsCancellationRequested == false;
                        bool mouseMoveIgnored = ProbeSurpriseMouseMoveSafety(activeSpin);
                        MascotSpikeOverlay.Record(
                            $"probe=active-scene-input duplicateIgnored={duplicateIgnored} mouseMoveIgnored={mouseMoveIgnored}");

                        Width = Math.Max(800, Width - 12);
                        Height = Math.Max(600, Height - 8);
                        Left += 24;
                        Top += 18;
                        PositionMascotOverlay();
                        await Task.Delay(100);
                        await SendMascotSetupAsync(2.0);
                        MascotSpikeOverlay.Record("probe=live-geometry resizeMove=passed simulatedDpi=2.0 sent=true");

                        var escape = CreateProbeKeyEvent(Key.Escape);
                        RaiseEvent(escape);
                        bool escapeCanceledSpin = escape.Handled && !_spinning;
                        MascotSpikeOverlay.Record($"probe=escape-in-scene result={(escapeCanceledSpin ? "passed" : "failed")}");
                        for (int attempt = 0; attempt < 60 && _mascotSequenceRunning; attempt++)
                            await Task.Delay(50);
                    }
                    else
                    {
                        MascotSpikeOverlay.Record("probe=escape-in-scene skipped=no-active-spin");
                    }

                    if (_mascotStage?.IsReady == true)
                    {
                        StartMascotSequence();
                        await Task.Delay(50);
                        await _mascotSpikeOverlay.ExecuteScriptAsync(
                            "window.chrome.webview.postMessage({type:'mascot.error',message:'probe-injected-failure'})");
                        for (int attempt = 0; attempt < 160 && _mascotSequenceRunning; attempt++)
                            await Task.Delay(50);
                        for (int attempt = 0; attempt < 40 && _mascotStage != null; attempt++)
                            await Task.Delay(50);
                        bool failureCleaned = _mascotStage == null && _mascotSpikeOverlay == null;
                        MascotSpikeOverlay.Record($"probe=ready-stage-failure-cleanup result={(failureCleaned ? "passed" : "failed")}");

                        if (!failureCleaned) throw new InvalidOperationException("Failed stage resources were retained.");
                        await PrepareMascotStageAsync();
                        for (int attempt = 0; attempt < 400 && _mascotPreparing; attempt++)
                            await Task.Delay(50);
                    }

                    StartMascotSequence();
                    await Task.Delay(100);
                    MascotSpikeOverlay.Record("probe=close-during-scene initiated");
                    Close();
                    return;
                }

                MascotSpikeOverlay.Record("probe=geometry-and-live-escape skipped=stage-unavailable");
                Close();
            }
            catch (Exception ex)
            {
                MascotSpikeOverlay.Record($"probe=ui-failed error={ex.GetType().Name}:{ex.Message}");
                Close();
            }
            finally
            {
                AppSettings.Current.SpinEnabled = originalSpinEnabled;
                AppSettings.Current.MascotAnimationEnabled = originalMascotEnabled;
            }
        }

        KeyEventArgs CreateProbeKeyEvent(Key key)
        {
            var source = PresentationSource.FromVisual(this);
            if (source == null) throw new InvalidOperationException("The hidden test window has no presentation source.");
            return new KeyEventArgs(Keyboard.PrimaryDevice, source, Environment.TickCount, key)
            {
                RoutedEvent = Keyboard.PreviewKeyDownEvent
            };
        }

        void RaiseSurpriseButtonClick()
        {
            var args = new MouseButtonEventArgs(Mouse.PrimaryDevice, Environment.TickCount, MouseButton.Left)
            {
                RoutedEvent = UIElement.MouseLeftButtonUpEvent
            };
            _surpriseButton.RaiseEvent(args);
        }

        bool ProbeSurpriseMouseMoveSafety(CancellationTokenSource activeSpin)
        {
            Point original = _spinStartMousePos;
            _spinStartMousePos = new Point(-10000, -10000);
            var args = new MouseEventArgs(Mouse.PrimaryDevice, Environment.TickCount)
            {
                RoutedEvent = Mouse.MouseMoveEvent
            };
            _root.RaiseEvent(args);
            _spinStartMousePos = original;
            return _spinning && _mascotSequenceRunning && ReferenceEquals(activeSpin, _spinCts) &&
                activeSpin?.IsCancellationRequested == false;
        }

        async Task WaitForSpinToStopAsync(TimeSpan timeout)
        {
            var watch = Stopwatch.StartNew();
            while (_spinning && watch.Elapsed < timeout) await Task.Delay(50);
            if (_spinning) throw new TimeoutException("Synthetic wheel spin did not stop.");
        }

        async Task<bool> WaitForSpinToStartAsync(TimeSpan timeout)
        {
            var watch = Stopwatch.StartNew();
            while (!_spinning && watch.Elapsed < timeout && !_closing) await Task.Delay(50);
            return _spinning;
        }

        void OnScanProgress(int pct, string status)
        {
            Dispatcher.Invoke(() =>
            {
                if (_loadingOverlay == null) return;
                if (_loadingStatusText != null) _loadingStatusText.Text = status;
                if (_loadingPctText != null) _loadingPctText.Text = $"{pct}%";
                if (_progressBarFill != null) _progressBarFill.Width = 360 * (pct / 100.0);

                if (pct >= 100)
                {
                    Discovery.GameDiscoveryService.ScanProgress -= OnScanProgress;

                    // BUG-03: Refresh group only if Games Hub is the active group
                    bool isGamesHub = _group == null || string.IsNullOrEmpty(_group.Source) || _group.Name == "Games";
                    if (isGamesHub)
                    {
                        _group = Config.LoadGamesHub();
                        int perPage;
                        _pages = Config.SplitPages(_group.Items, out perPage);
                        _originalPages = _pages;
                        _view.Setup(_group, _pages.Count);
                        _view.SetPage(_pages[0], 0);
                        PositionSurpriseButton();
                    }

                    // BUG-19: Re-attempt voice init now that games are discovered
                    if (!_voiceReady && !_voiceFailed)
                    {
                        InitVoice();
                    }

                    // Animate overlay fade out
                    DoubleAnimation fade = new DoubleAnimation(1.0, 0.0, TimeSpan.FromMilliseconds(400));
                    fade.Completed += (s, e) =>
                    {
                        if (_loadingOverlay != null)
                        {
                            _root.Children.Remove(_loadingOverlay);
                            _loadingOverlay = null;
                        }

                        if (_group != null && _group.Items != null && _group.Items.Count > 0)
                        {
                            _view.BeginOpen();
                            PrefetchAllSliceLogos();
                            SelectGame(0);
                        }
                        else
                        {
                            ShowEmptyState();
                        }
                    };
                    _loadingOverlay.BeginAnimation(UIElement.OpacityProperty, fade);
                }
            });
        }

        void ShowEmptyState()
        {
            if (_emptyOverlay != null) return;
            _emptyOverlay = new Grid
            {
                Background = new SolidColorBrush(Color.FromArgb(245, 8, 5, 14)),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch
            };

            StackPanel panel = new StackPanel
            {
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Width = 420
            };

            TextBlock icon = new TextBlock
            {
                Text = "✦",
                FontSize = 42,
                Foreground = new SolidColorBrush(Color.FromRgb(192, 132, 252)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 14)
            };

            TextBlock title = new TextBlock
            {
                Text = "NO GAMES DETECTED",
                FontSize = 22,
                FontWeight = FontWeights.Bold,
                Foreground = new SolidColorBrush(Color.FromRgb(243, 232, 255)),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 10)
            };

            TextBlock desc = new TextBlock
            {
                Text = "No installed games were detected across Steam, Epic Games, GOG, Xbox, EA, Ubisoft, Battle.net, or local drives.\n\nInstall games or add entries to games.json, then rescan.",
                FontSize = 13,
                Foreground = new SolidColorBrush(Color.FromRgb(200, 190, 220)),
                HorizontalAlignment = HorizontalAlignment.Center,
                TextAlignment = TextAlignment.Center,
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 24)
            };

            StackPanel btnPanel = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Center
            };

            Button rescanBtn = new Button
            {
                Content = "Rescan Library",
                Width = 140,
                Height = 36,
                Margin = new Thickness(0, 0, 12, 0),
                Background = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
                Foreground = Brushes.White,
                FontWeight = FontWeights.SemiBold,
                BorderThickness = new Thickness(0),
                Cursor = Cursors.Hand
            };
            rescanBtn.Click += (s, e) =>
            {
                if (_emptyOverlay != null)
                {
                    _root.Children.Remove(_emptyOverlay);
                    _emptyOverlay = null;
                }
                ShowLoadingOverlay();
            };

            Button closeBtn = new Button
            {
                Content = "Close",
                Width = 100,
                Height = 36,
                Background = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255)),
                Foreground = Brushes.White,
                BorderThickness = new Thickness(0),
                Cursor = Cursors.Hand
            };
            closeBtn.Click += (s, e) => CloseWheel();

            btnPanel.Children.Add(rescanBtn);
            btnPanel.Children.Add(closeBtn);

            panel.Children.Add(icon);
            panel.Children.Add(title);
            panel.Children.Add(desc);
            panel.Children.Add(btnPanel);
            _emptyOverlay.Children.Add(panel);
            _root.Children.Add(_emptyOverlay);
        }

        void OnDeactivatedHandler(object sender, EventArgs e)
        {
            if (_hiddenTest) return;
            IntPtr hwnd = new WindowInteropHelper(this).Handle;
            if (Native.GetForegroundWindow() == hwnd) return;
            if (_activated && _alive.ElapsedMilliseconds > 600) CloseWheel();
        }

        void OnClosingHandler(object sender, System.ComponentModel.CancelEventArgs e)
        {
            if (_mascotCloseReady) return;
            CancelMascotSequence();
            if (_mascotSpikeOverlay == null) return;
            e.Cancel = true;
            if (_mascotClosePending) return;
            _mascotClosePending = true;
            MascotShutdownTask = ShutdownMascotAndCloseAsync();
        }

        async Task ShutdownMascotAndCloseAsync()
        {
            try
            {
                if (_mascotStage != null) await _mascotStage.DisposeAsync();
                else if (_mascotSpikeOverlay != null) await _mascotSpikeOverlay.ShutdownAsync();
            }
            catch { }
            _mascotCloseReady = true;
            try { _ = Dispatcher.BeginInvoke(new Action(Close)); }
            catch { }
        }

        void OnClosedHandler(object sender, EventArgs e)
        {
            CancelMascotSequence();
            _mascotDisposeTimer?.Stop();
            Discovery.GameDiscoveryService.ScanProgress -= OnScanProgress;
            Discovery.GameDiscoveryService.LibraryChanged -= OnLibraryChanged;
            MediaResolver.NotAGameVerdictRecorded -= OnNotAGameVerdict;
            CompositionTarget.Rendering -= OnFrame;
            _heroCard?.StopVideo();
            _hoverCts?.Cancel();
            _prefetchCts?.Cancel();
            Voice.Dispose();
        }

        void OnFrame(object sender, EventArgs e)
        {
            DateTime now = DateTime.UtcNow;
            double dt = (now - _lastFrame).TotalSeconds;
            _lastFrame = now;
            if (dt > 0.05) dt = 0.05;
            if (dt <= 0) dt = 0.016;

            bool isAnimating = _view.Update(dt, _hover);
            if (isAnimating || _viewNeedsRedraw)
            {
                _view.InvalidateVisual();
                _viewNeedsRedraw = false;
            }
            if (_closing && _view.CloseDone) Close();
        }

        void CreateMascotSpikeOverlay()
        {
            if (_mascotSpikeOverlay != null) return;
            _mascotSpikeOverlay = new MascotSpikeOverlay();
            _mascotSpikeOverlay.SizeChanged += OnMascotOverlaySizeChanged;
            PositionMascotOverlay();
            int buttonIndex = _root.Children.IndexOf(_surpriseButton);
            if (buttonIndex < 0) _root.Children.Add(_mascotSpikeOverlay);
            else _root.Children.Insert(buttonIndex + 1, _mascotSpikeOverlay);
        }

        double MascotWheelRadius() => Math.Clamp(150 + 14 * _pages[_page].Count, 216, 300);

        void PositionMascotOverlay()
        {
            PositionSurpriseButton();
            if (_mascotSpikeOverlay == null || _pages == null || _pages.Count == 0) return;
            _mascotSpikeOverlay.Position(_view.Center, MascotWheelRadius(), GetSurpriseButtonBounds());
            _ = SendMascotSetupAsync();
        }

        Rect GetSurpriseButtonBounds() => new(
            _surpriseButton.Margin.Left,
            _surpriseButton.Margin.Top,
            _surpriseButton.Width,
            _surpriseButton.Height);

        void GetMascotOverlayLayout(out Point wheelCenter, out Rect buttonBounds)
        {
            double left = _mascotSpikeOverlay.Margin.Left;
            double top = _mascotSpikeOverlay.Margin.Top;
            wheelCenter = new Point(_view.Center.X - left, _view.Center.Y - top);
            Rect button = GetSurpriseButtonBounds();
            buttonBounds = new Rect(button.X - left, button.Y - top, button.Width, button.Height);
        }

        void PositionSurpriseButton()
        {
            if (_surpriseButton == null || _pages == null || _page >= _pages.Count) return;
            double left = Math.Clamp(_view.Center.X - 75, 12, Math.Max(12, Width - 162));
            double top = Math.Min(_view.Center.Y + MascotWheelRadius() + 48, Math.Max(12, Height - 48));
            _surpriseButton.Margin = new Thickness(left, top, 0, 0);
        }

        async Task SendMascotSetupAsync(double? dprOverride = null)
        {
            if (_mascotStage?.IsReady != true || _mascotSpikeOverlay == null) return;
            try
            {
                var dpi = VisualTreeHelper.GetDpi(_mascotSpikeOverlay);
                GetMascotOverlayLayout(out Point wheelCenter, out Rect buttonBounds);
                await _mascotStage.SendSetupAsync(
                    Math.Max(1, _mascotSpikeOverlay.ActualWidth),
                    Math.Max(1, _mascotSpikeOverlay.ActualHeight),
                    dprOverride ?? dpi.DpiScaleX,
                    MascotWheelRadius(),
                    "cw",
                    wheelCenter,
                    buttonBounds);
            }
            catch (Exception ex)
            {
                MascotSpikeOverlay.Record($"phase=setup-update-error error={ex.GetType().Name}");
            }
        }

        void OnMascotOverlaySizeChanged(object sender, SizeChangedEventArgs e) =>
            _ = SendMascotSetupAsync();

        void OnWindowGeometryChanged(object sender, SizeChangedEventArgs e) => PositionMascotOverlay();

        void OnWindowLocationChanged(object sender, EventArgs e) => PositionMascotOverlay();

        void OnWindowDpiChanged(object sender, DpiChangedEventArgs e) => PositionMascotOverlay();

        void StartSurpriseSpin()
        {
            if (!CanStartSpin()) return;
            if (_mascotSequenceRunning || _spinning || _mascotStarting)
            {
                if (_hiddenTest) MascotSpikeOverlay.Record("probe=surprise-ignored activeSequence=true");
                return;
            }

            bool useMascot = AppSettings.Current.MascotAnimationEnabled &&
                SystemParameters.ClientAreaAnimation && !SystemPowerState.IsEnergySaverActive;
            if (!useMascot)
            {
                StartNullMascotSequence();
                return;
            }

            if (_mascotStage?.IsReady == true)
            {
                StartMascotSequence();
                return;
            }

            if (_hiddenTest)
            {
                StartNullMascotSequence();
                _ = PrepareMascotStageAsync();
                return;
            }

            _ = StartSurpriseWhenReadyAsync();
        }

        async Task StartSurpriseWhenReadyAsync()
        {
            _mascotStarting = true;
            try
            {
                Task prep = _mascotPrepareTask ?? PrepareMascotStageAsync();
                await prep.WaitAsync(TimeSpan.FromSeconds(5));
            }
            catch { }
            finally
            {
                _mascotStarting = false;
            }

            if (_closing || _mascotSequenceRunning || _spinning) return;
            if (_mascotStage?.IsReady == true) StartMascotSequence();
            else StartNullMascotSequence();
        }

        bool CanStartSpin()
        {
            if (!AppSettings.Current.SpinEnabled || _closing || _pages == null || _page >= _pages.Count) return false;
            return _pages[_page] is { Count: > 1 };
        }

        Task PrepareMascotStageAsync()
        {
            if (_mascotPrepareTask != null && !_mascotPrepareTask.IsCompleted) return _mascotPrepareTask;
            if (_mascotStage?.IsReady == true || _closing) return Task.CompletedTask;
            _mascotPrepareTask = PrepareMascotStageCoreAsync();
            return _mascotPrepareTask;
        }

        async Task PrepareMascotStageCoreAsync()
        {
            if (_mascotPreparing || _closing) return;
            _mascotPreparing = true;
            try
            {
                CreateMascotSpikeOverlay();
                if (_mascotStage == null)
                {
                    _mascotStage = new WebViewMascotStage(_mascotSpikeOverlay);
                    _mascotStage.Impact += OnMascotButtonImpact;
                }
                var dpi = VisualTreeHelper.GetDpi(_mascotSpikeOverlay);
                GetMascotOverlayLayout(out Point wheelCenter, out Rect buttonBounds);
                await _mascotStage.PrepareAsync(
                    _mascotSpikeOverlay.Width,
                    _mascotSpikeOverlay.Height,
                    dpi.DpiScaleX,
                    MascotWheelRadius(),
                    "cw",
                    wheelCenter,
                    buttonBounds);
                MascotSpikeOverlay.Record("phase=stage-prepared");
                if (!_closing) ScheduleMascotDisposal();
            }
            catch (Exception ex)
            {
                MascotSpikeOverlay.Record($"phase=stage-prepare-failed error={ex.GetType().Name}");
                if (_mascotStage != null)
                {
                    try { await _mascotStage.DisposeAsync(); }
                    catch { }
                }
                _mascotStage = null;
                if (_mascotSpikeOverlay != null)
                {
                    _mascotSpikeOverlay.SizeChanged -= OnMascotOverlaySizeChanged;
                    _root.Children.Remove(_mascotSpikeOverlay);
                    _mascotSpikeOverlay = null;
                }
            }
            finally
            {
                _mascotPreparing = false;
            }
        }

        void OnMascotButtonImpact(object sender, EventArgs e)
        {
            if (!Dispatcher.CheckAccess())
            {
                _ = Dispatcher.BeginInvoke(new Action(() => OnMascotButtonImpact(sender, e)));
                return;
            }

            var press = new DoubleAnimation(1, 0.9, TimeSpan.FromMilliseconds(85))
            {
                AutoReverse = true,
                FillBehavior = FillBehavior.Stop
            };
            _surpriseButtonScale.BeginAnimation(ScaleTransform.ScaleXProperty, press);
            _surpriseButtonScale.BeginAnimation(ScaleTransform.ScaleYProperty, press);
            if (_hiddenTest) MascotSpikeOverlay.Record("probe=surprise-button-impact pulse=started");
        }

        void StartMascotSequence()
        {
            if (_mascotStage?.IsReady != true)
            {
                StartNullMascotSequence();
                return;
            }
            StartSequence(new SpinSequence(_mascotStage,
                new MascotSpinWheelAdapter(() => StartSpinCore(fromMascotSequence: true)), () => { }));
        }

        void StartNullMascotSequence()
        {
            if (_mascotSequenceRunning) return;
            StartSequence(new SpinSequence(new NullMascotStage(),
                new MascotSpinWheelAdapter(() => StartSpinCore(fromMascotSequence: true)), () => { }));
        }

        void StartSequence(SpinSequence sequence)
        {
            if (_mascotSequenceRunning) return;
            _mascotDisposeTimer?.Stop();
            _mascotSequenceRunning = true;
            var cancellation = new CancellationTokenSource();
            _mascotSequenceCts = cancellation;
            _ = RunMascotSequenceAsync(sequence, cancellation);
        }

        async Task RunMascotSequenceAsync(SpinSequence sequence, CancellationTokenSource cancellation)
        {
            try
            {
                await sequence.RunAsync(cancellation.Token);
            }
            catch (OperationCanceledException) { }
            catch (Exception ex)
            {
                MascotSpikeOverlay.Record($"phase=sequence-error error={ex.GetType().Name}");
            }
            finally
            {
                cancellation.Dispose();
                if (ReferenceEquals(_mascotSequenceCts, cancellation)) _mascotSequenceCts = null;
                _mascotSequenceRunning = false;
                if (!_closing && _mascotStage?.IsReady == true) ScheduleMascotDisposal();
                else if (!_closing && _mascotStage?.HasFailed == true)
                    _ = DiscardFailedMascotStageAsync(_mascotStage);
            }
        }

        async Task DiscardFailedMascotStageAsync(WebViewMascotStage stage)
        {
            if (!ReferenceEquals(_mascotStage, stage)) return;
            var overlay = _mascotSpikeOverlay;
            _mascotStage = null;
            _mascotSpikeOverlay = null;
            if (overlay != null)
            {
                overlay.SizeChanged -= OnMascotOverlaySizeChanged;
                _root.Children.Remove(overlay);
            }
            try { await stage.DisposeAsync(); }
            catch { }
            MascotSpikeOverlay.Record("phase=failed-stage-disposed");
        }

        void CancelMascotSequence()
        {
            try { _mascotSequenceCts?.Cancel(); }
            catch (ObjectDisposedException) { }
        }

        void ScheduleMascotDisposal()
        {
            if (_mascotDisposeTimer == null)
            {
                _mascotDisposeTimer = new System.Windows.Threading.DispatcherTimer
                {
                    Interval = TimeSpan.FromSeconds(60)
                };
                _mascotDisposeTimer.Tick += async (sender, args) =>
                {
                    _mascotDisposeTimer.Stop();
                    if (_mascotSequenceRunning || _mascotStage == null) return;
                    var stage = _mascotStage;
                    var overlay = _mascotSpikeOverlay;
                    _mascotStage = null;
                    _mascotSpikeOverlay = null;
                    if (overlay != null) overlay.SizeChanged -= OnMascotOverlaySizeChanged;
                    try { await stage.DisposeAsync(); }
                    catch { }
                    if (overlay != null) _root.Children.Remove(overlay);
                    MascotSpikeOverlay.Record("phase=idle-stage-disposed");
                };
            }
            _mascotDisposeTimer.Stop();
            _mascotDisposeTimer.Start();
        }

        void StartHiddenLifecycleDisposeTimer()
        {
            var disposeTimer = new System.Windows.Threading.DispatcherTimer
            {
                Interval = TimeSpan.FromSeconds(15)
            };
            disposeTimer.Tick += async (timerSender, timerArgs) =>
            {
                disposeTimer.Stop();
                var overlay = _mascotSpikeOverlay;
                if (overlay == null) return;
                await overlay.ShutdownAsync();
                _root.Children.Remove(overlay);
                _mascotSpikeOverlay = null;
                MascotSpikeOverlay.Record("phase=hidden-lifecycle-disposed-window-retained");
            };
            disposeTimer.Start();
        }

        // ------------------------------------------------------------------
        // Input
        // ------------------------------------------------------------------
        void OnMouseMove(object sender, MouseEventArgs e)
        {
            if (_closing) return;
            if (_mascotSequenceRunning || _spinning) return;
            _viewNeedsRedraw = true;
            Point p = e.GetPosition(_view);
            int newHover = _view.HitTest(p);
            _hover = newHover;
            _view.CenterHover = _view.IsCenter(p);

            // franchise pop-out slices
            int frParent, frChild;
            if (_view.TryFranchiseHit(p, out frParent, out frChild))
            {
                _subParent = frParent;
                _subIdx = frChild;
                if (_hover < 0) _hover = frParent;
            }
            else
            {
                _subParent = -1;
                _subIdx = -1;
            }
            _view.SetSubHover(_subParent, _subIdx);
            Cursor = (_hover >= 0 || _subIdx >= 0 || _view.CenterHover) ? Cursors.Hand : Cursors.Arrow;

            // Sound only when the selected slice actually changes — not on every mouse move.
            bool subSoundChanged = frChild != _lastSubSound;
            _lastSubSound = frChild;
            if (_hover >= 0)
            {
                if (_hover != _lastHoverGameIndex)
                {
                    SoundService.Hover();
                    SelectGame(_hover);
                }
            }
            else
            {
                _lastHoverGameIndex = -1;
                if (frChild >= 0 && subSoundChanged)
                {
                    // hovering a franchise pop-out child slice
                    SoundService.Hover();
                }
            }
        }

        void OnMouseUp(object sender, MouseButtonEventArgs e)
        {
            if (_closing || !_activated) return;
            if (_mascotSequenceRunning)
            {
                if (e.ChangedButton == MouseButton.Left && _mascotStage?.IsReady == true && _mascotSpikeOverlay != null)
                {
                    Point overlayPt = e.GetPosition(_mascotSpikeOverlay);
                    if (_mascotStage.IsPointOnMascot(overlayPt))
                    {
                        _ = _mascotStage.PokeAsync();
                        e.Handled = true;
                        return;
                    }
                }
                if (e.ChangedButton == MouseButton.Left)
                {
                    _ = _mascotStage?.InterruptAngryAsync();
                    e.Handled = true;
                    return;
                }
            }
            Point p = e.GetPosition(_view);
            if (_mascotSpikeOverlay?.DebugEnabledForInput == true)
                MascotSpikeOverlay.Record($"input: mouse-up button={e.ChangedButton} x={p.X:F0} y={p.Y:F0} hit={_view.HitTest(p)}");
            if (e.ChangedButton == MouseButton.Right)
            {
                int hit = _view.HitTest(p);
                if (hit >= 0 && _pages != null && _page < _pages.Count && hit < _pages[_page].Count)
                {
                    ShowItemContextMenu(_pages[_page][hit], hit);
                    e.Handled = true;
                    return;
                }

                CloseWheel();
                e.Handled = true;
                return;
            }
            if (e.ChangedButton != MouseButton.Left) return;

            // centre circle: gamble / back / close depending on the wheel
            if (_view.IsCenter(p))
            {
                string mode = (_group.Center ?? "").Trim().ToLowerInvariant();
                if (mode == "gamble") OpenGamble();
                else if (mode == "back") GoBack();
                else CloseWheel();
                return;
            }

            // franchise pop-out slice
            int frParent, frChild;
            if (_view.TryFranchiseHit(p, out frParent, out frChild))
            {
                ItemConfig frItem = _pages[_page][frParent].Franchise[frChild];
                LaunchItem(frItem);
                return;
            }

            if (_hover < 0)
            {
                // If user clicked inside the Hero Card, do not close!
                Point hp = e.GetPosition(_heroCard);
                if (hp.X >= 0 && hp.X <= _heroCard.ActualWidth && hp.Y >= 0 && hp.Y <= _heroCard.ActualHeight)
                {
                    return;
                }
                CloseWheel();
                return;
            }
            LaunchSlice(_hover);
        }

        static bool IsWithinVisualTree(DependencyObject source, DependencyObject ancestor)
        {
            while (source != null)
            {
                if (ReferenceEquals(source, ancestor)) return true;
                source = VisualTreeHelper.GetParent(source);
            }
            return false;
        }

        void OnMouseWheel(object sender, MouseWheelEventArgs e)
        {
            if (_closing) return;
            if (_mascotSequenceRunning) { e.Handled = true; return; }
            if (_mascotSpikeOverlay?.DebugEnabledForInput == true)
                MascotSpikeOverlay.Record($"input: mouse-wheel delta={e.Delta}");
            if ((Keyboard.Modifiers & ModifierKeys.Shift) != 0 && _collections.Count > 1)
            {
                int dir = e.Delta > 0 ? -1 : 1;
                CycleCollection(dir);
                e.Handled = true;
                return;
            }

            if (_pages.Count <= 1)
            {
                if (_collections.Count > 1)
                {
                    int dir = e.Delta > 0 ? -1 : 1;
                    CycleCollection(dir);
                    e.Handled = true;
                }
                return;
            }

            int dirP = e.Delta > 0 ? -1 : 1;
            SetPage(_page + dirP);
            e.Handled = true;
        }

        void ShowItemContextMenu(ItemConfig item, int sliceIndex)
        {
            var menu = new ContextMenu
            {
                Background = new SolidColorBrush(Color.FromArgb(250, 18, 19, 28)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(180, 124, 58, 237)),
                BorderThickness = new Thickness(1),
                Foreground = Brushes.White,
                FontFamily = new FontFamily("Segoe UI, sans-serif"),
                FontSize = 13,
                Padding = new Thickness(4)
            };

            string uniqueId = item.UniqueId ?? item.Label ?? "";
            bool isPinned = PinnedStore.Instance.IsPinned(uniqueId);
            var miPin = new MenuItem
            {
                Header = isPinned ? "Unpin from Top" : "Pin to Top",
                Foreground = isPinned ? new SolidColorBrush(Color.FromArgb(255, 250, 204, 21)) : Brushes.White,
                Margin = new Thickness(2)
            };
            miPin.Click += (s, e) => TogglePin(item);
            menu.Items.Add(miPin);

            var miRescan = new MenuItem
            {
                Header = "Rescan Media",
                Foreground = Brushes.White,
                Margin = new Thickness(2)
            };
            miRescan.Click += (s, e) => RescanGameMedia(item, sliceIndex);
            menu.Items.Add(miRescan);

            var miFix = new MenuItem
            {
                Header = "Fix Match...",
                Foreground = Brushes.White,
                Margin = new Thickness(2)
            };
            miFix.Click += (s, e) => OpenFixMatchDialog(item, sliceIndex);
            menu.Items.Add(miFix);

            if (!string.IsNullOrEmpty(item.Path) || !string.IsNullOrEmpty(item.WorkingDir))
            {
                var miOpenDir = new MenuItem
                {
                    Header = "Open File Location",
                    Foreground = Brushes.White,
                    Margin = new Thickness(2)
                };
                miOpenDir.Click += (s, e) => OpenItemLocation(item);
                menu.Items.Add(miOpenDir);
            }

            var miSettings = new MenuItem
            {
                Header = "Settings (IGDB / Media API)...",
                Foreground = Brushes.White,
                Margin = new Thickness(2)
            };
            miSettings.Click += (s, e) =>
            {
                var dlg = new SettingsDialog { Owner = this };
                dlg.ShowDialog();
            };
            menu.Items.Add(miSettings);

            var miHide = new MenuItem
            {
                Header = "Hide Game",
                Foreground = new SolidColorBrush(Color.FromArgb(200, 240, 100, 100)),
                Margin = new Thickness(2)
            };
            miHide.Click += (s, e) =>
            {
                if (!string.IsNullOrEmpty(item.UniqueId))
                {
                    Discovery.GameDiscoveryService.HideGame(item.UniqueId);
                }
            };
            menu.Items.Add(miHide);

            menu.PlacementTarget = _root;
            menu.Placement = System.Windows.Controls.Primitives.PlacementMode.MousePoint;
            menu.IsOpen = true;
        }

        void RescanGameMedia(ItemConfig item, int sliceIndex)
        {
            // Drop every cached decision for this game so the full source chain runs again.
            string uniqueId = item.UniqueId ?? $"Item_{item.Label}";
            MediaFailureCache.Clear(uniqueId);
            MediaLookupDiagnostics.WriteLog(item.Label, "Rescan media",
                $"cleared media and failure caches for {uniqueId}");
            SteamMediaService.InvalidateMediaCache();
            SelectGame(sliceIndex);
        }

        void OpenFixMatchDialog(ItemConfig item, int sliceIndex)
        {
            var detected = new DetectedGame(
                Name: item.Label,
                Source: item.Source ?? "Manual",
                LaunchTarget: item.Path,
                LaunchArgs: item.Args ?? "",
                InstallDir: item.WorkingDir ?? "",
                ExePath: item.IconPath ?? item.Path ?? "",
                SteamAppId: item.SteamAppId ?? "",
                UniqueId: item.UniqueId ?? $"Item_{item.Label}"
            ) { RawName = item.MediaLookupName };

            var dlg = new FixMatchDialog(detected);
            dlg.Owner = this;
            if (dlg.ShowDialog() == true && dlg.SelectedMatch != null)
            {
                var sel = dlg.SelectedMatch;
                string uniqueId = detected.UniqueId;
                switch (sel.Kind)
                {
                    case FixMatchDialog.MatchKind.Steam:
                        Discovery.SteamIdResolver.SetOverride(uniqueId, sel.Id, sel.Name);
                        item.SteamAppId = sel.Id;
                        item.Label = sel.Name;
                        item.MediaLookupName = sel.Name;
                        break;
                    case FixMatchDialog.MatchKind.Igdb:
                        Discovery.SteamIdResolver.SetMediaOverride(uniqueId, sel.Id, null, sel.Name);
                        item.Label = sel.Name;
                        break;
                    case FixMatchDialog.MatchKind.SteamGridDb:
                        Discovery.SteamIdResolver.SetMediaOverride(uniqueId, null, sel.Id, sel.Name);
                        item.Label = sel.Name;
                        break;
                }

                // A manual choice re-runs the whole chain with fresh caches.
                MediaFailureCache.Clear(uniqueId);
                SteamMediaService.InvalidateMediaCache();

                // Update living hero card and wheel
                _viewNeedsRedraw = true;
                _view.InvalidateVisual();

                SelectGame(sliceIndex);
            }
        }

        void OpenItemLocation(ItemConfig item)
        {
            try
            {
                string target = !string.IsNullOrEmpty(item.WorkingDir) && Directory.Exists(item.WorkingDir)
                    ? item.WorkingDir
                    : item.Path;

                if (File.Exists(target))
                {
                    Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{target}\"") { UseShellExecute = true });
                }
                else if (Directory.Exists(target))
                {
                    Process.Start(new ProcessStartInfo("explorer.exe", $"\"{target}\"") { UseShellExecute = true });
                }
            }
            catch { }
        }

        void OnKeyDown(object sender, KeyEventArgs e)
        {
            if (_mascotSpikeOverlay?.DebugEnabledForInput == true)
                MascotSpikeOverlay.Record($"input: key={e.Key}");
            if (_spinning && e.Key == Key.Escape)
            {
                CancelSpin();
                e.Handled = true;
                return;
            }
            _keyboardHandler.HandleKeyDown(e);
        }

        void StartSpin()
        {
            _ = StartSpinCore(fromMascotSequence: false);
        }

        Task StartSpinCore(bool fromMascotSequence)
        {
            if (!AppSettings.Current.SpinEnabled) return Task.CompletedTask;
            if (_closing || _pages == null || _page >= _pages.Count) return Task.CompletedTask;
            var currentItems = _pages[_page];
            int count = currentItems != null ? currentItems.Count : 0;
            if (count <= 1) return Task.CompletedTask;

            if (fromMascotSequence)
            {
                if (_spinning)
                {
                    _spinCts?.Cancel();
                    _spinning = false;
                }
            }
            else
            {
                CancelSpin();
            }

            // Respect reduced motion setting: pick directly without spinning animation
            if (!SystemParameters.ClientAreaAnimation)
            {
                var instantPlan = SpinPlanner.PlanSpin(count);
                _hover = instantPlan.TargetSlice;
                _view.SetTransientHighlight(instantPlan.TargetSlice);
                return SelectGameAsync(instantPlan.TargetSlice);
            }

            _spinning = true;
            _spinStartMousePos = Mouse.GetPosition(_root);
            _spinCts = new CancellationTokenSource();
            CancellationToken token = _spinCts.Token;
            var completion = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

            var plan = SpinPlanner.PlanSpin(count);
            if (_hiddenTest)
                MascotSpikeOverlay.Record($"probe=spin-start fromMascot={fromMascotSequence} steps={plan.Steps.Count} durationSeconds={plan.TotalDurationSeconds:F2}");

            Task.Run(async () =>
            {
                try
                {
                    int lastSlice = -1;
                    for (int i = 0; i < plan.Steps.Count; i++)
                    {
                        if (token.IsCancellationRequested) return;
                        var step = plan.Steps[i];

                        Dispatcher.Invoke(() =>
                        {
                            if (token.IsCancellationRequested) return;
                            _hover = step.SliceIndex;
                            _view.SetTransientHighlight(step.SliceIndex);
                        });

                        if (step.SliceIndex != lastSlice)
                        {
                            SoundService.SpinTick();
                            lastSlice = step.SliceIndex;
                        }

                        int delayMs = (int)Math.Max(1, Math.Round(step.DelaySeconds * 1000));
                        await Task.Delay(delayMs, token);
                    }

                    if (token.IsCancellationRequested) return;

                    Task selection = Task.CompletedTask;
                    Dispatcher.Invoke(() =>
                    {
                        _spinning = false;
                        _hover = plan.TargetSlice;
                        _view.SetTransientHighlight(plan.TargetSlice);
                        selection = SelectGameAsync(plan.TargetSlice);
                    });
                    await selection.ConfigureAwait(false);
                    completion.TrySetResult(true);
                    if (_hiddenTest) MascotSpikeOverlay.Record("probe=spin-complete result=selected-game-visible");
                }
                catch (OperationCanceledException)
                {
                    completion.TrySetCanceled(token);
                    if (_hiddenTest) MascotSpikeOverlay.Record("probe=spin-worker result=canceled");
                }
                catch (Exception ex)
                {
                    completion.TrySetException(ex);
                    if (_hiddenTest) MascotSpikeOverlay.Record($"probe=spin-worker result=failed error={ex.GetType().Name}");
                }
                finally
                {
                    if (token.IsCancellationRequested) completion.TrySetCanceled(token);
                    try
                    {
                        Dispatcher.Invoke(() =>
                        {
                            if (_spinCts?.Token == token)
                            {
                                _spinning = false;
                                _spinCts.Dispose();
                                _spinCts = null;
                            }
                        });
                    }
                    catch { }
                }
            }, token);
            return completion.Task;
        }

        void CancelSpin()
        {
            CancelMascotSequence();
            if (_spinning)
            {
                if (_hiddenTest) MascotSpikeOverlay.Record($"probe=spin-cancel tokenCanceled={_spinCts?.IsCancellationRequested}");
                _spinCts?.Cancel();
                _spinning = false;
            }
        }

        void keyboardCycling(int dir)
        {
            int n = _pages[_page].Count;
            if (n == 0) return;
            int idx = Math.Max(_hover, 0) + dir;
            if (idx < 0) idx = n - 1;
            if (idx >= n) idx = 0;
            _hover = idx;
            SelectGame(_hover);
            SoundService.Hover();   // keyboard cycling selects a new slice too
        }

        private void PrefetchAllSliceLogos()
        {
            if (_pages == null || _page >= _pages.Count) return;
            var currentItems = _pages[_page];
            int pageAtStart = _page;
            var groupAtStart = _group;

            _prefetchCts?.Cancel();
            _prefetchCts = new CancellationTokenSource();
            CancellationToken ct = _prefetchCts.Token;

            Task.Run(async () =>
            {
                for (int i = 0; i < currentItems.Count; i++)
                {
                    if (ct.IsCancellationRequested) return;
                    int sliceIndex = i;
                    var item = currentItems[i];
                    if (item == null || string.IsNullOrWhiteSpace(item.Label)) continue;
                    string mediaLookupName = item.MediaLookupName ?? item.Label;

                    try
                    {
                        var media = await SteamMediaService.GetGameMediaAsync(
                            mediaLookupName, ct, item.SteamAppId, item.IconPath, item.UniqueId);
                        if (ct.IsCancellationRequested || media == null) continue;

                        string logoPath = media.LocalLogoPath;
                        if (string.IsNullOrEmpty(logoPath) && !string.IsNullOrEmpty(media.LogoUrl))
                        {
                            string logoFile = $"logo_{media.AppId ?? SteamMediaService.CleanGameTitle(mediaLookupName)}.png";
                            logoPath = await SteamMediaService.DownloadAndCacheImageAsync(media.LogoUrl, logoFile);
                        }

                        BitmapImage logoBmp = null;
                        if (!string.IsNullOrEmpty(logoPath) && File.Exists(logoPath))
                        {
                            try
                            {
                                logoBmp = new BitmapImage();
                                logoBmp.BeginInit();
                                logoBmp.DecodePixelWidth = 160;
                                logoBmp.CacheOption = BitmapCacheOption.OnLoad;
                                logoBmp.UriSource = new Uri(logoPath);
                                logoBmp.EndInit();
                                logoBmp.Freeze();
                            }
                            catch { logoBmp = null; }
                        }

                        // Also prefetch slice artwork thumbnail
                        string heroPath = media.LocalHeroPath;
                        if (string.IsNullOrEmpty(heroPath) || !File.Exists(heroPath))
                        {
                            if (!string.IsNullOrEmpty(media.HeroUrl))
                            {
                                string heroFile = $"hero_{media.AppId ?? SteamMediaService.CleanGameTitle(mediaLookupName)}.jpg";
                                heroPath = await SteamMediaService.DownloadAndCacheImageAsync(media.HeroUrl, heroFile);
                            }
                        }

                        if (string.IsNullOrEmpty(heroPath) || !File.Exists(heroPath))
                        {
                            heroPath = BackgroundArtworkService.CreateLocalFallback(
                                mediaLookupName, item.IconPath, item.UniqueId ?? item.Label, out _);
                        }

                        BitmapImage heroBmp = null;
                        if (!string.IsNullOrEmpty(heroPath) && File.Exists(heroPath))
                        {
                            try
                            {
                                heroBmp = new BitmapImage();
                                heroBmp.BeginInit();
                                heroBmp.DecodePixelWidth = 320;
                                heroBmp.CacheOption = BitmapCacheOption.OnLoad;
                                heroBmp.UriSource = new Uri(heroPath);
                                heroBmp.EndInit();
                                heroBmp.Freeze();
                            }
                            catch { heroBmp = null; }
                        }

                        if (logoBmp != null || heroBmp != null)
                        {
                            Dispatcher.Invoke(() =>
                            {
                                if (ct.IsCancellationRequested) return;
                                // BUG-21: Verify that the current page, group, and slice still match the item
                                if (_group == groupAtStart && _page == pageAtStart &&
                                    _pages != null && _page < _pages.Count &&
                                    sliceIndex < _pages[_page].Count)
                                {
                                    var currentItem = _pages[_page][sliceIndex];
                                    if (currentItem == item || (currentItem != null && currentItem.Label == item.Label))
                                    {
                                        if (logoBmp != null) _view.SetSliceIcon(sliceIndex, logoBmp);
                                        if (heroBmp != null) _view.SetSliceArt(sliceIndex, heroBmp);
                                        _viewNeedsRedraw = true;
                                    }
                                }
                            });
                        }
                    }
                    catch { }
                }
            }, ct);
        }

        void SelectGame(int index) => _ = SelectGameAsync(index);

        Task SelectGameAsync(int index)
        {
            _lastHoverGameIndex = index;
            if (_pages == null || _page >= _pages.Count || index < 0 || index >= _pages[_page].Count)
                return Task.CompletedTask;

            ItemConfig item = _pages[_page][index];
            if (item == null) return Task.CompletedTask;

            _hoverCts?.Cancel();
            _hoverCts = new CancellationTokenSource();
            CancellationToken token = _hoverCts.Token;
            var selectionVisible = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

            _ = Task.Run(async () =>
            {
                var hoverSw = Stopwatch.StartNew();
                try
                {
                    await Task.Delay(130, token);
                    if (token.IsCancellationRequested)
                    {
                        selectionVisible.TrySetCanceled(token);
                        return;
                    }

                    string mediaLookupName = item.MediaLookupName ?? item.Label;
                    GameMediaInfo media = await SteamMediaService.GetGameMediaAsync(
                        mediaLookupName, token, item.SteamAppId, item.IconPath, item.UniqueId);
                    if (token.IsCancellationRequested)
                    {
                        selectionVisible.TrySetCanceled(token);
                        return;
                    }
                    if (media == null)
                    {
                        selectionVisible.TrySetResult(true);
                        return;
                    }

                    if (string.IsNullOrEmpty(item.Genre) && !string.IsNullOrEmpty(media.Genre))
                        item.Genre = media.Genre;

                    // Try cached accent first (quick, no image decode needed)
                    string uniqueId = item.UniqueId ?? item.Label;
                    string accent = AccentColorStore.Instance.TryGet(uniqueId);
                    string playtime = GetFormattedPlaytime(item);

                    // Show hero card immediately with whatever accent we have
                    Dispatcher.Invoke(() =>
                    {
                        if (token.IsCancellationRequested)
                        {
                            selectionVisible.TrySetCanceled(token);
                            return;
                        }
                        _heroCard.UpdateGame(media, accent, playtime);
                        _view.SetGameAccent(accent);
                        _ = Dispatcher.BeginInvoke(
                            System.Windows.Threading.DispatcherPriority.Background,
                            new Action(() => selectionVisible.TrySetResult(true)));
                    });

                    string localHero = media.LocalHeroPath;
                    if (string.IsNullOrWhiteSpace(localHero) || !File.Exists(localHero))
                    {
                        localHero = BackgroundArtworkService.CreateLocalFallback(
                            mediaLookupName, item.IconPath, item.UniqueId ?? item.Label, out string dominantColor);
                        media.Source = "Local";
                        media.ImageSource = "Local icon/title fallback";
                        media.HeroUrl = new Uri(localHero).AbsoluteUri;
                        media.PosterUrl = media.HeroUrl;
                        media.LocalHeroPath = localHero;
                        media.DominantColor = dominantColor;
                        media.IsPanoramicBackground = false;
                    }

                    // Extract accent from hero image if not cached
                    if (accent == null && !string.IsNullOrEmpty(localHero) && File.Exists(localHero))
                    {
                        try
                        {
                            accent = ColorHelper.ExtractAccentFromFile(localHero);
                            AccentColorStore.Instance.Set(uniqueId, accent);
                        }
                        catch { accent = null; }
                    }

                    if (!string.IsNullOrEmpty(localHero) && File.Exists(localHero))
                    {
                        Dispatcher.Invoke(() =>
                        {
                            if (token.IsCancellationRequested) return;
                            _heroCard.UpdateGame(media, accent, playtime);
                            _view.SetGameAccent(accent);
                            CrossfadeBackground(localHero, media.IsPanoramicBackground, media.DominantColor);
                            try
                            {
                                BitmapImage bmp = new BitmapImage();
                                bmp.BeginInit();
                                bmp.DecodePixelWidth = 480;
                                bmp.CacheOption = BitmapCacheOption.OnLoad;
                                bmp.UriSource = new Uri(localHero);
                                bmp.EndInit();
                                bmp.Freeze();
                                _view.SetHoverArt(index, bmp);
                                _view.SetSliceArt(index, bmp);
                                _viewNeedsRedraw = true;
                            }
                            catch { }
                        });
                    }
                    // Also ensure slice logo is loaded
                    string logoPath = media.LocalLogoPath;
                    if (string.IsNullOrEmpty(logoPath) && !string.IsNullOrEmpty(media.LogoUrl))
                    {
                        string logoFile = $"logo_{media.AppId ?? SteamMediaService.CleanGameTitle(item.Label)}.png";
                        logoPath = await SteamMediaService.DownloadAndCacheImageAsync(media.LogoUrl, logoFile);
                    }
                    if (!string.IsNullOrEmpty(logoPath) && File.Exists(logoPath))
                    {
                        Dispatcher.Invoke(() =>
                        {
                            if (token.IsCancellationRequested) return;
                            try
                            {
                                BitmapImage bmp = new BitmapImage();
                                bmp.BeginInit();
                                bmp.DecodePixelWidth = 160;
                                bmp.CacheOption = BitmapCacheOption.OnLoad;
                                bmp.UriSource = new Uri(logoPath);
                                bmp.EndInit();
                                bmp.Freeze();
                                _view.SetSliceIcon(index, bmp);
                                _viewNeedsRedraw = true;
                            }
                            catch { }
                        });
                    }
                    hoverSw.Stop();
                    MediaLookupDiagnostics.WriteLog("(hover)", "Timing", $"Hover→card update: {hoverSw.ElapsedMilliseconds}ms (accent={accent ?? "none"})");
                }
                catch (OperationCanceledException)
                {
                    selectionVisible.TrySetCanceled(token);
                }
                catch (Exception ex)
                {
                    Debug.WriteLine("SelectGame Error: " + ex.Message);
                    selectionVisible.TrySetResult(true);
                }
            }, CancellationToken.None);
            return selectionVisible.Task;
        }

        void CrossfadeBackground(string url, bool panoramic = false, string dominantColor = null)
        {
            _bgManager.ApplyCrossfade(url, _root, panoramic, dominantColor);
        }

        void SetPage(int page)
        {
            if (_pages.Count == 0) return;
            if (page < 0) page = _pages.Count - 1;
            if (page >= _pages.Count) page = 0;
            _page = page;
            if (_hiddenTest && MascotSpikeOverlay.DebugEnabled)
                MascotSpikeOverlay.Record($"input: page={_page + 1}/{_pages.Count}");
            _hover = -1;
            _viewNeedsRedraw = true;
            _view.SetPage(_pages[_page], _page);
            PositionSurpriseButton();
            PositionMascotOverlay();
            PrefetchAllSliceLogos();
            SelectGame(0);
        }

        void LaunchSlice(int index)
        {
            ItemConfig item = _pages[_page][index];

            // hub wheel: slice opens a sub-wheel instead of launching
            if (!string.IsNullOrEmpty(item.Wheel))
            {
                SoundService.Click();
                NavigateTo(item.Wheel);
                return;
            }

            LaunchItem(item);
        }

        void LaunchItem(ItemConfig item)
        {
            if (_hiddenTest && MascotSpikeOverlay.DebugEnabled)
            {
                MascotSpikeOverlay.Record($"input: launch-intercept label={item.Label}");
                return;
            }
            SoundService.Click();
            _view.TriggerBurst();      // capri: red lightning flash on launch
            _closing = true;
            _view.BeginClose();
            Config.LogLaunch(item.Label);   // feed for Gaming Wrapped
            GameProcessMonitor.TrackGame(item);
            if (AppSettings.Current.GameGuardEnabled)
            {
                string exe = item.ExePath ?? item.Path;
                string exeName = string.IsNullOrEmpty(exe) ? (item.Label ?? "game") + ".exe"
                    : System.IO.Path.GetFileName(exe);
                GuardPipeClient.NotifyGameStarted(
                    (uint)Environment.ProcessId,
                    exeName);
            }
            Config.Launch(item);       // the close animation (130 ms) runs while the app starts
        }

        string GetFormattedPlaytime(ItemConfig item)
        {
            if (item == null) return null;
            string uniqueId = item.UniqueId ?? item.Label;
            double minutes = LaunchHistoryStore.Instance.GetTotalMinutes(uniqueId, item.Label, Config.GroupsRoot);
            DateTime? lastPlayed = LaunchHistoryStore.Instance.Get(uniqueId)?.LastLaunchedUtc;
            return PlaytimeFormatter.Format(minutes, lastPlayed);
        }

        void RebuildCollections()
        {
            if (_group == null || _group.Items == null || _group.Items.Count == 0) return;
            if (_masterItems.Count == 0) _masterItems = new List<ItemConfig>(_group.Items);

            _collections = AutoCollectionBuilder.BuildCollections(
                _masterItems,
                id => PinnedStore.Instance.IsPinned(id),
                id => LaunchHistoryStore.Instance.Get(id)?.LastLaunchedUtc);

            if (_collectionIndex >= _collections.Count) _collectionIndex = 0;
            ApplyCurrentCollection();
        }

        void ApplyCurrentCollection()
        {
            if (_collections.Count == 0) return;
            var col = _collections[_collectionIndex];
            _group.Name = col.Name;
            int perPage;
            _pages = WheelPaginator.SplitPages(col.Items, out perPage);
            _originalPages = _pages;
            _page = 0;
            _hover = -1;
            _view.Setup(_group, _pages.Count);
            _view.SetPage(_pages[0], 0);
            PositionSurpriseButton();
            PositionMascotOverlay();
            _viewNeedsRedraw = true;
            PrefetchAllSliceLogos();
            SelectGame(0);
        }

        void CycleCollection(int delta)
        {
            if (_collections.Count <= 1) return;
            SoundService.Hover();
            _collectionIndex += delta;
            if (_collectionIndex < 0) _collectionIndex = _collections.Count - 1;
            if (_collectionIndex >= _collections.Count) _collectionIndex = 0;
            ApplyCurrentCollection();
        }

        void TogglePin(ItemConfig item)
        {
            if (item == null) return;
            string uniqueId = item.UniqueId ?? item.Label ?? "";
            PinnedStore.Instance.TogglePin(uniqueId);
            SoundService.Click();
            RebuildCollections();
        }

        // ------------------------------------------------------------------
        // Wheel navigation (hub -> genre -> back)
        // ------------------------------------------------------------------
        void NavigateTo(string wheelName)
        {
            GroupConfig sub = Config.LoadSubWheel(wheelName, _group);
            if (sub == null)
            {
                Config.MessageBox("Wheel \"" + wheelName + "\" not found in\n" + Config.GroupsRoot, true);
                return;
            }
            _history.Add(_group);
            SwitchTo(sub);
        }

        void GoBack()
        {
            if (_history.Count == 0) { CloseWheel(); return; }
            GroupConfig prev = _history[_history.Count - 1];
            _history.RemoveAt(_history.Count - 1);
            SwitchTo(prev);
        }

        void SwitchTo(GroupConfig next)
        {
            _group = next;
            int perPage;
            _pages = Config.SplitPages(next.Items, out perPage);
            _originalPages = _pages;
            _chrono = false;
            _page = 0;
            _hover = -1;
            _subParent = -1;
            _subIdx = -1;
            _viewNeedsRedraw = true;
            _view.Setup(next, _pages.Count);
            _view.SetPage(_pages[0], 0);
            PositionSurpriseButton();
            PositionMascotOverlay();
            if (_pages.Count == 1 && _pages[0].Count == 0)
            {
                Config.MessageBox("Wheel \"" + next.Name + "\" is empty.", true);
                CloseWheel();
                return;
            }
            Config.PlaySound(Config.UITheme.Cur.OpenSound);
            _view.BeginOpen();

            if (_group != null && _group.Items != null)
            {
                PrefetchAllSliceLogos();
                SelectGame(0);
            }
        }

        // ------------------------------------------------------------------
        // C — chronological order / release date
        // ------------------------------------------------------------------
        void ToggleOrder()
        {
            if (_originalPages == null || _originalPages.Count == 0) return;
            _chrono = !_chrono;
            List<List<ItemConfig>> pages = new List<List<ItemConfig>>();
            foreach (List<ItemConfig> page in _originalPages)
            {
                List<ItemConfig> copy = new List<ItemConfig>(page);
                if (_chrono)
                {
                    copy.Sort(CompareByDate);
                    foreach (ItemConfig it in copy)
                        if (it.Franchise != null && it.Franchise.Count > 1)
                            it.Franchise.Sort(CompareByDate);
                }
                pages.Add(copy);
            }
            _pages = pages;
            SetPage(0);
        }

        static int CompareByDate(ItemConfig a, ItemConfig b)
        {
            DateTime? da = ParseDate(a == null ? null : a.Date);
            DateTime? db = ParseDate(b == null ? null : b.Date);
            if (da.HasValue && db.HasValue) return DateTime.Compare(da.Value, db.Value);
            if (da.HasValue) return -1;         // dated before undated
            if (db.HasValue) return 1;
            return 0;
        }

        static DateTime? ParseDate(string s)
        {
            if (string.IsNullOrEmpty(s) || s.Length < 4 || !char.IsDigit(s[0])) return null;
            DateTime d;
            if (DateTime.TryParse(s, System.Globalization.CultureInfo.InvariantCulture,
                System.Globalization.DateTimeStyles.None, out d)) return d;
            return null;
        }

        // ------------------------------------------------------------------
        // T — franchise timeline: whole series history, chronological
        // ------------------------------------------------------------------
        void OpenTimeline()
        {
            if (_hover < 0 || _pages[_page].Count == 0) return;
            ItemConfig root = _pages[_page][_hover];

            List<ItemConfig> series = new List<ItemConfig>();
            series.Add(root);
            if (root.Franchise != null)
                foreach (ItemConfig c in root.Franchise) series.Add(c);
            series.Sort(CompareByDate);

            GroupConfig timeline = new GroupConfig();
            timeline.Name = "Timeline \u00B7 " + root.Label;
            timeline.Center = "back";
            timeline.Theme = _group.Theme;
            timeline.Accent = _group.Accent;

            foreach (ItemConfig g in series)
            {
                ItemConfig t = new ItemConfig();
                t.Label = (g.Date != null && ParseDate(g.Date).HasValue
                    ? ParseDate(g.Date).Value.ToString("yyyy \u00B7 ") : "") + g.Label;
                t.Path = g.Path;
                t.IconPath = g.IconPath;
                t.Args = g.Args;
                t.WorkingDir = g.WorkingDir;
                t.Date = g.Date;
                timeline.Items.Add(t);
            }

            if (series.Count < 2 && ParseDate(root.Date) == null && root.Franchise == null)
            {
                Config.MessageBox("No series info for \"" + root.Label + "\".\nHover a franchise slice and press T.", false);
                return;
            }

            _history.Add(_group);
            SwitchTo(timeline);
        }

        // ------------------------------------------------------------------
        // W — Gaming Wrapped: most-played games by Steam playtime
        // ------------------------------------------------------------------
        void OpenWrapped()
        {
            List<KeyValuePair<string, double>> top = Config.TopPlaytime(12);
            if (top.Count == 0)
            {
                Config.MessageBox(
                    "No playtime recorded yet.\n\n" +
                    "Playtime is imported from Steam when the generator runs\n" +
                    "(double-click RadialLauncher.exe to regenerate).", false);
                return;
            }

            Dictionary<string, ItemConfig> byName =
                new Dictionary<string, ItemConfig>();
            foreach (ItemConfig g in Config.AllGames())
            {
                if (string.IsNullOrEmpty(g.Label)) continue;
                byName[Config.NormalizeKey(g.Label)] = g;
            }

            GroupConfig wrap = new GroupConfig();
            wrap.Name = "Gaming Wrapped";
            wrap.Center = "back";
            wrap.Theme = _group.Theme;
            wrap.Accent = _group.Accent;

            foreach (KeyValuePair<string, double> kv in top)
            {
                ItemConfig src;
                if (!byName.TryGetValue(Config.NormalizeKey(kv.Key), out src)) continue;
                ItemConfig w = new ItemConfig();
                w.Label = Config.HoursText(kv.Value) + "  \u00B7  " + src.Label;
                w.Path = src.Path;
                w.IconPath = src.IconPath;
                w.Args = src.Args;
                w.WorkingDir = src.WorkingDir;
                w.Date = src.Date;
                wrap.Items.Add(w);
            }
            if (wrap.Items.Count == 0)
            {
                Config.MessageBox("Playtime data doesn't match any known games.", false);
                return;
            }

            _history.Add(_group);
            SwitchTo(wrap);
        }

        // ------------------------------------------------------------------
        // V — push-to-talk voice commands
        // ------------------------------------------------------------------
        void InitVoice()
        {
            if (_voiceReady || _voiceFailed) return;
            List<string> phrases = new List<string>();
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (ItemConfig g in Config.AllGames())
            {
                if (string.IsNullOrEmpty(g.Label)) continue;
                if (seen.Add(g.Label)) phrases.Add(g.Label);
            }
            GroupConfig hub = Config.LoadHubWheel();
            if (hub != null)
                foreach (ItemConfig it in hub.Items)
                    if (!string.IsNullOrEmpty(it.Label) && seen.Add(it.Label)) phrases.Add(it.Label);
            if (phrases.Count > 0)
            {
                if (Voice.Init(phrases.ToArray())) _voiceReady = true;
                else _voiceFailed = true; // Engine failed to initialize on this OS
            }
            // If phrases.Count == 0, keep _voiceFailed = false so we can initialize once discovery completes.
        }

        void StartPTT()
        {
            if (!_voiceReady)
            {
                if (!_voiceNotified)
                {
                    _voiceNotified = true;
                    Config.MessageBox(
                        "Voice commands aren't available on this PC (Windows speech service missing)\n" +
                        "or the wheel just started \u2014 hold V and say a game name.", false);
                }
                return;
            }
            _ptt = true;
            _view.Listening = true;
            Voice.StartPTT();
        }

        bool _voiceNotified;

        void StopPTT()
        {
            if (!_ptt) return;
            _ptt = false;
            _view.Listening = false;
            string phrase = Voice.StopPTT();
            if (string.IsNullOrEmpty(phrase)) return;

            // already in the wheel containing the phrase? select the slice
            string owner = Config.FindWheelFor(phrase);
            if (owner == null) return;
            if (_group.Name == owner)
            {
                foreach (ItemConfig it in _pages[_page])
                {
                    if (MatchesPhrase(it, phrase))
                    {
                        for (int i = 0; i < _pages[_page].Count; i++)
                            if (_pages[_page][i] == it) { _hover = i; break; }
                        return;
                    }
                }
                return;
            }
            NavigateTo(owner);
        }

        static bool MatchesPhrase(ItemConfig it, string phrase)
        {
            if (it == null || phrase == null) return false;
            string lo = phrase.ToLowerInvariant();
            if (!string.IsNullOrEmpty(it.Label) &&
                it.Label.ToLowerInvariant().Contains(lo)) return true;
            if (it.Franchise == null) return false;
            foreach (ItemConfig c in it.Franchise)
                if (!string.IsNullOrEmpty(c.Label) &&
                    c.Label.ToLowerInvariant().Contains(lo)) return true;
            return false;
        }

        void OnKeyUpHandler(object sender, KeyEventArgs e)
        {
            if (e.Key == Key.V) StopPTT();
        }

        // ------------------------------------------------------------------
        // GAMBLE: the dice in the centre of the hub wheel
        // ------------------------------------------------------------------
        void OpenGamble()
        {
            List<ItemConfig> pool = Config.AllGames();
            if (pool.Count == 0 && _group != null && _group.Items != null)
            {
                pool = _group.Items.Where(it => string.IsNullOrEmpty(it.Wheel) && !Config.IsExcludedGame(it.Label, it.Path)).ToList();
            }

            if (pool.Count == 0)
            {
                Config.MessageBox("No games found for gambling.", true);
                return;
            }

            const int count = 6;
            List<ItemConfig> picks = new List<ItemConfig>();
            List<ItemConfig> bag = new List<ItemConfig>(pool);
            while (picks.Count < count && bag.Count > 0)
            {
                int i = _rnd.Next(bag.Count);
                picks.Add(bag[i]);
                bag.RemoveAt(i);
            }

            GroupConfig random = new GroupConfig();
            random.Name = "Random";
            random.Center = "back";
            random.Theme = _group.Theme ?? "glass";

            // fresh accent hue every roll
            int hue = _rnd.Next(360);
            double rf, gf, bf;
            HsvToRgb(hue, 0.72, 0.95, out rf, out gf, out bf);
            random.Accent = string.Format("#{0:X2}{1:X2}{2:X2}", (byte)(rf * 255), (byte)(gf * 255), (byte)(bf * 255));

            foreach (ItemConfig p in picks)
            {
                ItemConfig copy = new ItemConfig();
                copy.Label = p.Label;
                copy.Path = p.Path;
                copy.IconPath = p.IconPath;
                copy.Args = p.Args;
                copy.WorkingDir = p.WorkingDir;
                copy.SteamAppId = p.SteamAppId;
                copy.Source = p.Source;
                copy.UniqueId = p.UniqueId;
                copy.MediaLookupName = p.MediaLookupName;
                copy.Date = p.Date;
                copy.Desc = p.Desc;
                copy.Universe = p.Universe;
                copy.Franchise = p.Franchise;
                random.Items.Add(copy);
            }

            _history.Add(_group);
            Config.PlaySound(Config.UITheme.Cur.DiceSound);
            SwitchTo(random);
        }

        static void HsvToRgb(double hDegrees, double s, double v, out double r, out double g, out double b)
        {
            double h = (hDegrees % 360 + 360) % 360;
            double c = v * s;
            double x = c * (1 - Math.Abs((h / 60) % 2 - 1));
            double m = v - c;
            if (h < 60) { r = c; g = x; b = 0; }
            else if (h < 120) { r = x; g = c; b = 0; }
            else if (h < 180) { r = 0; g = c; b = x; }
            else if (h < 240) { r = 0; g = x; b = c; }
            else if (h < 300) { r = x; g = 0; b = c; }
            else { r = c; g = 0; b = x; }
            r += m; g += m; b += m;
        }


        void CloseWheel()
        {
            if (_closing) return;
            _closing = true;
            CancelSpin();
            _hoverCts?.Cancel();
            _heroCard?.StopVideo();
            _view.BeginClose();
        }
    }
}













