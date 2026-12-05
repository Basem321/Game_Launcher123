#nullable enable
using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace RadialLauncher;

public class SettingsDialog : Window
{
    private TextBox _clientIdBox = null!;
    private PasswordBox _clientSecretBox = null!;
    private PasswordBox _steamGridDbKeyBox = null!;
    private TextBox _proxyUrlBox = null!;
    private CheckBox _soundsEnabledBox = null!;
    private Slider _soundVolumeSlider = null!;
    private TextBlock _soundVolumeLabel = null!;
    private CheckBox _accentColorsBox = null!;
    private CheckBox _slideArtworkBox = null!;
    private CheckBox _spinEnabledBox = null!;
    private CheckBox _mascotAnimationBox = null!;
    private CheckBox _mascotEasterEggVoiceBox = null!;
    private CheckBox _gameGuardEnabledBox = null!;
    private TextBlock _statusText = null!;
    private Button _testBtn = null!;
    private Button _saveBtn = null!;

    public SettingsDialog()
    {
        Title = "Radial Launcher Settings";
        Width = 620;
        Height = 720;
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        ResizeMode = ResizeMode.NoResize;

        BuildUI();
        LoadCurrentSettings();
    }

    private void BuildUI()
    {
        var outerBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(245, 14, 11, 20)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(220, 147, 51, 234)),
            BorderThickness = new Thickness(1.5),
            CornerRadius = new CornerRadius(16),
            Padding = new Thickness(24)
        };

        var mainGrid = new Grid();
        mainGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Header
        mainGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) }); // Form
        mainGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Footer buttons

        // 1. Header
        var headerGrid = new Grid { Margin = new Thickness(0, 0, 0, 20) };
        headerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        headerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var headerStack = new StackPanel();
        var titleText = new TextBlock
        {
            Text = "SETTINGS & MEDIA PROVIDERS",
            FontFamily = new FontFamily("Segoe UI Variable Display, Segoe UI, sans-serif"),
            FontSize = 18,
            FontWeight = FontWeights.Bold,
            Foreground = new SolidColorBrush(Color.FromRgb(240, 240, 255))
        };
        var subText = new TextBlock
        {
            Text = "Configure IGDB trailers and SteamGridDB artwork for games without Steam media.",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromArgb(180, 190, 190, 210)),
            Margin = new Thickness(0, 4, 0, 0)
        };
        headerStack.Children.Add(titleText);
        headerStack.Children.Add(subText);
        Grid.SetColumn(headerStack, 0);

        var closeBtn = new Border
        {
            Width = 32,
            Height = 32,
            CornerRadius = new CornerRadius(16),
            Background = new SolidColorBrush(Color.FromArgb(80, 255, 255, 255)),
            Cursor = Cursors.Hand
        };
        var closeTxt = new TextBlock
        {
            Text = "✕",
            FontSize = 13,
            Foreground = Brushes.White,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center
        };
        closeBtn.Child = closeTxt;
        closeBtn.MouseEnter += (s, e) => closeBtn.Background = new SolidColorBrush(Color.FromArgb(180, 239, 68, 68));
        closeBtn.MouseLeave += (s, e) => closeBtn.Background = new SolidColorBrush(Color.FromArgb(80, 255, 255, 255));
        closeBtn.MouseLeftButtonUp += (s, e) => Close();
        Grid.SetColumn(closeBtn, 1);

        headerGrid.Children.Add(headerStack);
        headerGrid.Children.Add(closeBtn);
        Grid.SetRow(headerGrid, 0);

        // 2. Form content
        var formStack = new StackPanel();

        // Guide / Helper box
        var guideBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(120, 25, 20, 38)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(80, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(12),
            Margin = new Thickness(0, 0, 0, 18)
        };
        var guideStack = new StackPanel();
        var guideTitle = new TextBlock
        {
            Text = "How to get free Twitch / IGDB API Keys:",
            FontSize = 12.5,
            FontWeight = FontWeights.SemiBold,
            Foreground = new SolidColorBrush(Color.FromRgb(216, 180, 254))
        };
        var guideStep1 = new TextBlock
        {
            Text = "1. Go to dev.twitch.tv/console/apps (free Twitch Developer account).",
            FontSize = 11.5,
            Foreground = new SolidColorBrush(Color.FromArgb(200, 200, 210, 230)),
            Margin = new Thickness(0, 3, 0, 0)
        };
        var guideStep2 = new TextBlock
        {
            Text = "2. Click 'Register Your Application' (OAuth Redirect: http://localhost, Category: Game Integration).",
            FontSize = 11.5,
            Foreground = new SolidColorBrush(Color.FromArgb(200, 200, 210, 230)),
            Margin = new Thickness(0, 2, 0, 0)
        };
        var guideStep3 = new TextBlock
        {
            Text = "3. Copy the Client ID, click 'New Secret', and paste them below.",
            FontSize = 11.5,
            Foreground = new SolidColorBrush(Color.FromArgb(200, 200, 210, 230)),
            Margin = new Thickness(0, 2, 0, 6)
        };

        var linkBtn = new TextBlock
        {
            Text = "➜ Open Twitch Developer Console (dev.twitch.tv/console/apps)",
            FontSize = 11.5,
            FontWeight = FontWeights.Bold,
            Foreground = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
            Cursor = Cursors.Hand
        };
        linkBtn.MouseLeftButtonUp += (s, e) =>
        {
            try
            {
                Process.Start(new ProcessStartInfo("https://dev.twitch.tv/console/apps") { UseShellExecute = true });
            }
            catch { }
        };

        guideStack.Children.Add(guideTitle);
        guideStack.Children.Add(guideStep1);
        guideStack.Children.Add(guideStep2);
        guideStack.Children.Add(guideStep3);
        guideStack.Children.Add(linkBtn);
        guideBorder.Child = guideStack;
        formStack.Children.Add(guideBorder);

        // Client ID Field
        var clientIdLabel = new TextBlock
        {
            Text = "IGDB / Twitch Client ID",
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = Brushes.White,
            Margin = new Thickness(0, 0, 0, 4)
        };
        var clientIdBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 25, 22, 36)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(100, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(8, 6, 8, 6),
            Margin = new Thickness(0, 0, 0, 12)
        };
        _clientIdBox = new TextBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Foreground = Brushes.White,
            FontSize = 13,
            CaretBrush = Brushes.White
        };
        clientIdBorder.Child = _clientIdBox;
        formStack.Children.Add(clientIdLabel);
        formStack.Children.Add(clientIdBorder);

        // Client Secret Field
        var clientSecretLabel = new TextBlock
        {
            Text = "IGDB / Twitch Client Secret",
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = Brushes.White,
            Margin = new Thickness(0, 0, 0, 4)
        };
        var clientSecretBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 25, 22, 36)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(100, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(8, 6, 8, 6),
            Margin = new Thickness(0, 0, 0, 12)
        };
        _clientSecretBox = new PasswordBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Foreground = Brushes.White,
            FontSize = 13,
            CaretBrush = Brushes.White
        };
        clientSecretBorder.Child = _clientSecretBox;
        formStack.Children.Add(clientSecretLabel);
        formStack.Children.Add(clientSecretBorder);

        var steamGridDbLabel = new TextBlock
        {
            Text = "SteamGridDB API Key",
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = Brushes.White,
            Margin = new Thickness(0, 0, 0, 4)
        };
        var steamGridDbBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 25, 22, 36)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(100, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(8, 6, 8, 6),
            Margin = new Thickness(0, 0, 0, 6)
        };
        _steamGridDbKeyBox = new PasswordBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Foreground = Brushes.White,
            FontSize = 13,
            CaretBrush = Brushes.White
        };
        steamGridDbBorder.Child = _steamGridDbKeyBox;
        formStack.Children.Add(steamGridDbLabel);
        formStack.Children.Add(steamGridDbBorder);

        var steamGridDbLink = new TextBlock
        {
            Text = "➜ Get an API key from SteamGridDB profile settings",
            FontSize = 11.5,
            FontWeight = FontWeights.Bold,
            Foreground = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
            Cursor = Cursors.Hand,
            Margin = new Thickness(0, 0, 0, 6)
        };
        steamGridDbLink.MouseLeftButtonUp += (s, e) =>
        {
            try { Process.Start(new ProcessStartInfo("https://www.steamgriddb.com/profile/preferences/api") { UseShellExecute = true }); }
            catch { }
        };
        formStack.Children.Add(steamGridDbLink);

        // Media Proxy URL field (optional; empty = disabled)
        var proxyLabel = new TextBlock
        {
            Text = "Media Proxy URL (optional, empty = disabled)",
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = Brushes.White,
            Margin = new Thickness(0, 6, 0, 4)
        };
        var proxyBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 25, 22, 36)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(100, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(8, 6, 8, 6),
            Margin = new Thickness(0, 0, 0, 4)
        };
        _proxyUrlBox = new TextBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Foreground = Brushes.White,
            FontSize = 13,
            CaretBrush = Brushes.White
        };
        proxyBorder.Child = _proxyUrlBox;
        formStack.Children.Add(proxyLabel);
        formStack.Children.Add(proxyBorder);

        var proxyHint = new TextBlock
        {
            Text = "Optional Cloudflare Worker that resolves media for end users without API keys. " +
                   "Base URL only, e.g. https://your-worker.example.workers.dev",
            FontSize = 10.5,
            TextWrapping = TextWrapping.Wrap,
            Foreground = new SolidColorBrush(Color.FromArgb(130, 170, 170, 195)),
            Margin = new Thickness(0, 0, 0, 8)
        };
        formStack.Children.Add(proxyHint);

        // Sound effects section (hover ticks / launch click)
        var soundsBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(120, 25, 20, 38)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(80, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(12),
            Margin = new Thickness(0, 0, 0, 18)
        };
        var soundsStack = new StackPanel();
        soundsStack.Children.Add(new TextBlock
        {
            Text = "SOUND EFFECTS",
            FontSize = 12.5,
            FontWeight = FontWeights.SemiBold,
            Foreground = new SolidColorBrush(Color.FromRgb(216, 180, 254))
        });
        _soundsEnabledBox = new CheckBox
        {
            Content = "UI sounds (hover ticks & launch click)",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromArgb(210, 210, 220, 240)),
            Margin = new Thickness(0, 8, 0, 0),
            Cursor = Cursors.Hand
        };
        soundsStack.Children.Add(_soundsEnabledBox);

        var volumeRow = new Grid { Margin = new Thickness(0, 10, 0, 0) };
        volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        volumeRow.Children.Add(new TextBlock
        {
            Text = "Volume",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromArgb(210, 210, 220, 240)),
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(0, 0, 10, 0)
        });
        _soundVolumeSlider = new Slider
        {
            Minimum = 0,
            Maximum = 1,
            TickFrequency = 0.05,
            SmallChange = 0.05,
            LargeChange = 0.1,
            IsSnapToTickEnabled = false,
            VerticalAlignment = VerticalAlignment.Center,
            Cursor = Cursors.Hand
        };
        Grid.SetColumn(_soundVolumeSlider, 1);
        _soundVolumeLabel = new TextBlock
        {
            Text = "40%",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromRgb(168, 85, 247)),
            VerticalAlignment = VerticalAlignment.Center,
            MinWidth = 38,
            TextAlignment = TextAlignment.Right,
            Margin = new Thickness(10, 0, 0, 0)
        };
        Grid.SetColumn(_soundVolumeLabel, 2);
        _soundVolumeSlider.ValueChanged += (s, e) =>
        {
            _soundVolumeLabel.Text = $"{Math.Round(_soundVolumeSlider.Value * 100)}%";
        };
        var testSoundBtn = new Button
        {
            Content = "Test",
            FontSize = 11,
            Padding = new Thickness(8, 2, 8, 2),
            Margin = new Thickness(8, 0, 0, 0),
            Background = new SolidColorBrush(Color.FromArgb(50, 147, 51, 234)),
            Foreground = new SolidColorBrush(Color.FromRgb(216, 180, 254)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(120, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            Cursor = Cursors.Hand
        };
        Grid.SetColumn(testSoundBtn, 3);
        testSoundBtn.Click += (s, e) =>
        {
            AppSettings.Current.SoundVolume = _soundVolumeSlider.Value;
            AppSettings.Current.SoundsEnabled = _soundsEnabledBox.IsChecked == true;
            SoundService.Hover();
        };
        volumeRow.Children.Add(_soundVolumeSlider);
        volumeRow.Children.Add(_soundVolumeLabel);
        volumeRow.Children.Add(testSoundBtn);
        soundsStack.Children.Add(volumeRow);

        soundsStack.Children.Add(new TextBlock
        {
            Text = "Sounds are stored in settings.json and ignored silently when no audio device is present.",
            FontSize = 10.5,
            TextWrapping = TextWrapping.Wrap,
            Foreground = new SolidColorBrush(Color.FromArgb(130, 170, 170, 195)),
            Margin = new Thickness(0, 8, 0, 0)
        });
        soundsBorder.Child = soundsStack;
        formStack.Children.Add(soundsBorder);

        // Appearance section (visual preferences and animation toggles)
        var appearanceBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(120, 25, 20, 36)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(90, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(12),
            Margin = new Thickness(0, 8, 0, 0)
        };
        var appearanceStack = new StackPanel();
        appearanceStack.Children.Add(new TextBlock
        {
            Text = "APPEARANCE",
            FontSize = 10,
            FontWeight = FontWeights.Bold,
            Foreground = new SolidColorBrush(Color.FromArgb(200, 192, 132, 252)),
            Margin = new Thickness(0, 0, 0, 6)
        });
        _accentColorsBox = new CheckBox
        {
            Content = "Dynamic Accent Colors",
            Foreground = Brushes.White,
            Margin = new Thickness(0, 0, 0, 4)
        };
        _slideArtworkBox = new CheckBox
        {
            Content = "Slice Artwork Covers",
            Foreground = Brushes.White,
            Margin = new Thickness(0, 0, 0, 4)
        };
        _spinEnabledBox = new CheckBox
        {
            Content = "Spin Animation (Surprise Me)",
            Foreground = Brushes.White
        };
        _mascotAnimationBox = new CheckBox
        {
            Content = "Mascot Animation",
            Foreground = Brushes.White,
            Margin = new Thickness(0, 4, 0, 0)
        };
        _mascotEasterEggVoiceBox = new CheckBox
        {
            Content = "Mascot easter egg voice",
            Foreground = Brushes.White,
            Margin = new Thickness(0, 4, 0, 0)
        };
        _gameGuardEnabledBox = new CheckBox
        {
            Content = "Game Guard network protection (Beta)",
            Foreground = Brushes.White,
            Margin = new Thickness(0, 4, 0, 0)
        };
        appearanceStack.Children.Add(_accentColorsBox);
        appearanceStack.Children.Add(_slideArtworkBox);
        appearanceStack.Children.Add(_spinEnabledBox);
        appearanceStack.Children.Add(_mascotAnimationBox);
        appearanceStack.Children.Add(_mascotEasterEggVoiceBox);
        appearanceStack.Children.Add(_gameGuardEnabledBox);
        appearanceBorder.Child = appearanceStack;
        formStack.Children.Add(appearanceBorder);

        // Test button & status text row
        var testGrid = new Grid { Margin = new Thickness(0, 4, 0, 0) };
        testGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        testGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

        _testBtn = new Button
        {
            Content = "Test Connection",
            Padding = new Thickness(14, 6, 14, 6),
            Background = new SolidColorBrush(Color.FromArgb(180, 50, 45, 75)),
            Foreground = Brushes.White,
            BorderBrush = new SolidColorBrush(Color.FromArgb(120, 147, 51, 234)),
            BorderThickness = new Thickness(1),
            Cursor = Cursors.Hand
        };
        _testBtn.Click += async (s, e) => await TestConnectionAsync();
        Grid.SetColumn(_testBtn, 0);

        _statusText = new TextBlock
        {
            Text = "",
            FontSize = 12,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(12, 0, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis
        };
        Grid.SetColumn(_statusText, 1);

        testGrid.Children.Add(_testBtn);
        testGrid.Children.Add(_statusText);
        formStack.Children.Add(testGrid);

        Grid.SetRow(formStack, 1);

        // 3. Footer buttons and attribution
        var footerGrid = new Grid { Margin = new Thickness(0, 20, 0, 0) };
        footerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var attrStack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        attrStack.Children.Add(new TextBlock
        {
            Text = "Game data provided by IGDB",
            FontSize = 11,
            Foreground = new SolidColorBrush(Color.FromArgb(140, 160, 160, 190))
        });
        attrStack.Children.Add(new TextBlock
        {
            Text = "Artwork via SteamGridDB",
            FontSize = 11,
            Foreground = new SolidColorBrush(Color.FromArgb(140, 160, 160, 190))
        });
        attrStack.Children.Add(new TextBlock
        {
            Text = "About: RobotExpressive model by Quaternius (CC0)",
            FontSize = 11,
            Foreground = new SolidColorBrush(Color.FromArgb(140, 160, 160, 190))
        });
        Grid.SetColumn(attrStack, 0);

        var btnStack = new StackPanel { Orientation = Orientation.Horizontal };
        var cancelBtn = new Button
        {
            Content = "Cancel",
            Padding = new Thickness(16, 7, 16, 7),
            Margin = new Thickness(0, 0, 10, 0),
            Background = new SolidColorBrush(Color.FromArgb(80, 60, 60, 80)),
            Foreground = Brushes.White,
            BorderThickness = new Thickness(0),
            Cursor = Cursors.Hand
        };
        cancelBtn.Click += (s, e) => Close();

        _saveBtn = new Button
        {
            Content = "Save Settings",
            Padding = new Thickness(18, 7, 18, 7),
            Background = new SolidColorBrush(Color.FromArgb(220, 147, 51, 234)),
            Foreground = Brushes.White,
            FontWeight = FontWeights.SemiBold,
            BorderThickness = new Thickness(0),
            Cursor = Cursors.Hand
        };
        _saveBtn.Click += (s, e) =>
        {
            SaveSettings();
            Close();
        };

        btnStack.Children.Add(cancelBtn);
        btnStack.Children.Add(_saveBtn);
        Grid.SetColumn(btnStack, 1);

        footerGrid.Children.Add(attrStack);
        footerGrid.Children.Add(btnStack);
        Grid.SetRow(footerGrid, 2);

        mainGrid.Children.Add(headerGrid);
        mainGrid.Children.Add(formStack);
        mainGrid.Children.Add(footerGrid);

        outerBorder.Child = mainGrid;
        Content = outerBorder;

        outerBorder.MouseLeftButtonDown += (s, e) =>
        {
            if (e.ButtonState == MouseButtonState.Pressed)
                DragMove();
        };
    }

    private void LoadCurrentSettings()
    {
        var settings = AppSettings.Current;
        _clientIdBox.Text = settings.IgdbClientId ?? "";
        _clientSecretBox.Password = settings.IgdbClientSecret ?? "";
        _steamGridDbKeyBox.Password = settings.SteamGridDbApiKey ?? "";
        _proxyUrlBox.Text = settings.MediaProxyUrl ?? "";
        _soundsEnabledBox.IsChecked = settings.SoundsEnabled;
        _soundVolumeSlider.Value = Math.Clamp(settings.SoundVolume, 0, 1);
        _soundVolumeLabel.Text = $"{Math.Round(_soundVolumeSlider.Value * 100)}%";
        _accentColorsBox.IsChecked = settings.AccentColors;
        _slideArtworkBox.IsChecked = settings.SlideArtwork;
        _spinEnabledBox.IsChecked = settings.SpinEnabled;
        _mascotAnimationBox.IsChecked = settings.MascotAnimationEnabled;
        _mascotEasterEggVoiceBox.IsChecked = settings.MascotEasterEggVoice;
        _gameGuardEnabledBox.IsChecked = settings.GameGuardEnabled;
    }

    private void SaveSettings()
    {
        var settings = AppSettings.Current;
        string oldId = settings.IgdbClientId ?? "";
        string oldSecret = settings.IgdbClientSecret ?? "";
        string oldSgdb = settings.SteamGridDbApiKey ?? "";
        string oldProxy = settings.MediaProxyUrl ?? "";

        settings.IgdbClientId = _clientIdBox.Text.Trim();
        settings.IgdbClientSecret = _clientSecretBox.Password.Trim();
        settings.SteamGridDbApiKey = _steamGridDbKeyBox.Password.Trim();
        settings.MediaProxyUrl = AppSettings.NormalizeProxyUrl(_proxyUrlBox.Text);
        settings.SoundsEnabled = _soundsEnabledBox.IsChecked == true;
        settings.SoundVolume = Math.Clamp(_soundVolumeSlider.Value, 0, 1);
        settings.AccentColors = _accentColorsBox.IsChecked == true;
        settings.SlideArtwork = _slideArtworkBox.IsChecked == true;
        settings.SpinEnabled = _spinEnabledBox.IsChecked == true;
        settings.MascotAnimationEnabled = _mascotAnimationBox.IsChecked == true;
        settings.MascotEasterEggVoice = _mascotEasterEggVoiceBox.IsChecked == true;
        settings.GameGuardEnabled = _gameGuardEnabledBox.IsChecked == true;
        MediaLookupDiagnostics.WriteLog("(settings)", "Sound",
            $"enabled={settings.SoundsEnabled}; volume={settings.SoundVolume:0.00}");

        bool credentialsChanged =
            !string.Equals(oldId, settings.IgdbClientId, StringComparison.Ordinal) ||
            !string.Equals(oldSecret, settings.IgdbClientSecret, StringComparison.Ordinal) ||
            !string.Equals(oldSgdb, settings.SteamGridDbApiKey, StringComparison.Ordinal);
        bool proxyChanged = !string.Equals(oldProxy, settings.MediaProxyUrl, StringComparison.Ordinal);

        RadialLauncher.App.CompositionRoot.Current.IgdbMediaService.InvalidateToken();
        if (!settings.Save())
        {
            MessageBox.Show("Failed to save settings. Please check directory permissions.", "Error", MessageBoxButton.OK, MessageBoxImage.Error);
        }
        else
        {
            // Any key/credential change invalidates per-source failure knowledge,
            // and a proxy switch invalidates proxy results as well.
            if (credentialsChanged)
            {
                MediaFailureCache.ClearAll();
                MediaLookupDiagnostics.WriteLog("(settings)", "Failure cache",
                    "cleared: IGDB/SteamGridDB credentials changed");
            }
            if (proxyChanged)
            {
                MediaFailureCache.ClearAll();
            }
            SteamMediaService.InvalidateMediaCache();
        }
    }

    private async Task TestConnectionAsync()
    {
        string id = _clientIdBox.Text.Trim();
        string sec = _clientSecretBox.Password.Trim();
        string sgdb = _steamGridDbKeyBox.Password.Trim();

        _testBtn.IsEnabled = false;
        _statusText.Foreground = new SolidColorBrush(Color.FromRgb(216, 180, 254));
        _statusText.Text = "Testing keys (IGDB + SteamGridDB)...";

        try
        {
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(12));
            Task<(bool ok, string msg)> igdbTask = RadialLauncher.App.CompositionRoot.Current.IgdbMediaService.TestConnectionAsync(id, sec, cts.Token);
            Task<(bool ok, string msg)> sgdbTask = SteamGridDbService.TestConnectionAsync(sgdb, cts.Token);
            await Task.WhenAll(igdbTask, sgdbTask);

            var (igdbOk, igdbMsg) = igdbTask.Result;
            var (sgdbOk, sgdbMsg) = sgdbTask.Result;

            _statusText.Foreground = new SolidColorBrush(
                igdbOk && sgdbOk ? Color.FromRgb(74, 222, 128) : Color.FromRgb(248, 113, 113));
            _statusText.Text = $"IGDB: {(igdbOk ? "✔ OK" : "✖ " + igdbMsg)}   |   SteamGridDB: {(sgdbOk ? "✔ OK" : "✖ " + sgdbMsg)}";
            MediaLookupDiagnostics.WriteLog("(settings)", "Test keys",
                $"IGDB={igdbMsg}; SteamGridDB={sgdbMsg}");
        }
        catch (Exception ex)
        {
            _statusText.Foreground = new SolidColorBrush(Color.FromRgb(248, 113, 113));
            _statusText.Text = "✖ " + ex.Message;
        }
        finally
        {
            _testBtn.IsEnabled = true;
        }
    }
}

