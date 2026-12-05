#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using RadialLauncher.Discovery;

namespace RadialLauncher;

/// <summary>Manual match dialog: searches Steam, IGDB and SteamGridDB and lets the user
/// pick the correct entry. The choice is stored in overrides.json with top priority.</summary>
public class FixMatchDialog : Window
{
    private readonly DetectedGame _game;
    private TextBox _searchBox = null!;
    private StackPanel _resultsPanel = null!;
    private TextBlock _statusText = null!;
    private ProgressBar _loadingBar = null!;
    private StackPanel _tabBar = null!;
    private CancellationTokenSource? _searchCts;

    public enum MatchKind { Steam, Igdb, SteamGridDb }

    public sealed record ManualMatch(MatchKind Kind, string Id, string Name);

    public ManualMatch? SelectedMatch { get; private set; }

    private MatchKind _activeTab = MatchKind.Steam;

    public FixMatchDialog(DetectedGame game)
    {
        _game = game;

        Title = $"Fix Match - {game.Name}";
        Width = 620;
        Height = 560;
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        ResizeMode = ResizeMode.NoResize;

        BuildUI();
        Loaded += async (s, e) =>
        {
            string defaultQuery = NameCleaner.Clean(game.Name ?? "");
            if (string.IsNullOrWhiteSpace(defaultQuery)) defaultQuery = game.Name ?? "";
            _searchBox.Text = defaultQuery;
            _searchBox.SelectAll();
            _searchBox.Focus();
            await PerformSearchAsync(defaultQuery);
        };
    }

    private void BuildUI()
    {
        var outerBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(245, 15, 16, 24)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(220, 124, 58, 237)),
            BorderThickness = new Thickness(1.5),
            CornerRadius = new CornerRadius(16),
            Padding = new Thickness(24)
        };

        var mainLayout = new Grid();
        mainLayout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Header
        mainLayout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Source tabs
        mainLayout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Search Bar
        mainLayout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); // Status / Progress
        mainLayout.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) }); // Results

        // 1. Header
        var headerGrid = new Grid();
        headerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        headerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var headerStack = new StackPanel();
        headerStack.Children.Add(new TextBlock
        {
            Text = "FIX MATCH",
            FontSize = 18,
            FontWeight = FontWeights.Bold,
            Foreground = new SolidColorBrush(Color.FromRgb(240, 240, 255))
        });
        headerStack.Children.Add(new TextBlock
        {
            Text = $"Search Steam, IGDB and SteamGridDB for \"{_game.Name}\", then pick the correct entry. " +
                   "The choice is saved with top priority in overrides.json.",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromArgb(180, 180, 190, 210)),
            Margin = new Thickness(0, 4, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis
        });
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

        // 2. Source tabs
        _tabBar = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 18, 0, 4) };
        AddTabButton("Steam", MatchKind.Steam);
        AddTabButton("IGDB", MatchKind.Igdb);
        AddTabButton("SteamGridDB", MatchKind.SteamGridDb);
        Grid.SetRow(_tabBar, 1);

        // 3. Search Bar
        var searchGrid = new Grid { Margin = new Thickness(0, 10, 0, 10) };
        searchGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        searchGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var searchBorder = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 25, 27, 40)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(120, 124, 58, 237)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(10, 6, 10, 6)
        };

        _searchBox = new TextBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Foreground = Brushes.White,
            FontFamily = new FontFamily("Segoe UI, sans-serif"),
            FontSize = 14,
            CaretBrush = Brushes.White
        };
        _searchBox.KeyDown += async (s, e) =>
        {
            if (e.Key == Key.Enter)
            {
                e.Handled = true;
                await PerformSearchAsync(_searchBox.Text);
            }
        };
        searchBorder.Child = _searchBox;
        Grid.SetColumn(searchBorder, 0);

        var searchBtn = new Button
        {
            Content = "Search",
            Margin = new Thickness(10, 0, 0, 0),
            Padding = new Thickness(16, 6, 16, 6),
            Background = new SolidColorBrush(Color.FromArgb(220, 124, 58, 237)),
            Foreground = Brushes.White,
            FontWeight = FontWeights.SemiBold,
            BorderThickness = new Thickness(0),
            Cursor = Cursors.Hand
        };
        searchBtn.Click += async (s, e) => await PerformSearchAsync(_searchBox.Text);
        Grid.SetColumn(searchBtn, 1);

        searchGrid.Children.Add(searchBorder);
        searchGrid.Children.Add(searchBtn);
        Grid.SetRow(searchGrid, 2);

        // 4. Status Text & Progress Bar
        var statusStack = new StackPanel { Margin = new Thickness(0, 0, 0, 8) };
        _loadingBar = new ProgressBar
        {
            Height = 3,
            IsIndeterminate = true,
            Visibility = Visibility.Collapsed,
            Foreground = new SolidColorBrush(Color.FromRgb(147, 51, 234)),
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0)
        };
        _statusText = new TextBlock
        {
            Text = "",
            FontSize = 12,
            Foreground = new SolidColorBrush(Color.FromArgb(180, 160, 170, 190)),
            Margin = new Thickness(0, 4, 0, 0)
        };
        statusStack.Children.Add(_loadingBar);
        statusStack.Children.Add(_statusText);
        Grid.SetRow(statusStack, 3);

        // 5. Results List
        var scrollViewer = new ScrollViewer
        {
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        _resultsPanel = new StackPanel();
        scrollViewer.Content = _resultsPanel;
        Grid.SetRow(scrollViewer, 4);

        mainLayout.Children.Add(headerGrid);
        mainLayout.Children.Add(_tabBar);
        mainLayout.Children.Add(searchGrid);
        mainLayout.Children.Add(statusStack);
        mainLayout.Children.Add(scrollViewer);

        outerBorder.Child = mainLayout;
        Content = outerBorder;

        outerBorder.MouseLeftButtonDown += (s, e) =>
        {
            if (e.ButtonState == MouseButtonState.Pressed)
                DragMove();
        };
    }

    private void AddTabButton(string label, MatchKind kind)
    {
        var border = new Border
        {
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(16, 6, 16, 6),
            Margin = new Thickness(0, 0, 8, 0),
            Cursor = Cursors.Hand,
            Tag = kind
        };
        border.Child = new TextBlock { Text = label, FontSize = 12.5, FontWeight = FontWeights.SemiBold };
        border.MouseLeftButtonUp += async (s, e) =>
        {
            if (_activeTab == kind) return;
            _activeTab = kind;
            RefreshTabStyles();
            await PerformSearchAsync(_searchBox.Text);
        };
        _tabBar.Children.Add(border);
        if (kind == _activeTab) RefreshTabStyles();
    }

    private void RefreshTabStyles()
    {
        foreach (var child in _tabBar.Children)
        {
            if (child is Border border && border.Tag is MatchKind kind)
            {
                bool active = kind == _activeTab;
                border.Background = new SolidColorBrush(active ? Color.FromArgb(220, 124, 58, 237) : Color.FromArgb(70, 255, 255, 255));
                var text = (TextBlock)border.Child;
                text.Foreground = active ? Brushes.White : new SolidColorBrush(Color.FromArgb(190, 210, 210, 230));
            }
        }
    }

    private async Task PerformSearchAsync(string query)
    {
        query = query.Trim();
        if (string.IsNullOrWhiteSpace(query)) return;

        _searchCts?.Cancel();
        _searchCts = new CancellationTokenSource();
        var ct = _searchCts.Token;

        _loadingBar.Visibility = Visibility.Visible;
        _statusText.Text = $"Searching {SourceLabel(_activeTab)} for \"{query}\"...";
        _resultsPanel.Children.Clear();

        try
        {
            List<(string Id, string Name, string ImageUrl)> results = _activeTab switch
            {
                MatchKind.Steam => await SearchSteamOptions(query, ct),
                MatchKind.Igdb => await SearchIgdbOptions(query, ct),
                _ => await SearchSgdbOptions(query, ct)
            };
            if (ct.IsCancellationRequested) return;

            _loadingBar.Visibility = Visibility.Collapsed;

            if (results.Count == 0)
            {
                _statusText.Text = $"No {SourceLabel(_activeTab)} results for this query. Try a different term.";
                return;
            }

            _statusText.Text = $"Found {results.Count} result(s) on {SourceLabel(_activeTab)} — click one to save the match:";
            foreach (var result in results.Take(12))
            {
                _resultsPanel.Children.Add(CreateResultCard(result.Id, result.Name, result.ImageUrl));
            }
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            _loadingBar.Visibility = Visibility.Collapsed;
            _statusText.Text = $"Search failed: {ex.Message}";
        }
    }

    private static string SourceLabel(MatchKind kind) => kind switch
    {
        MatchKind.Steam => "Steam",
        MatchKind.Igdb => "IGDB",
        _ => "SteamGridDB"
    };

    private async Task<List<(string Id, string Name, string ImageUrl)>> SearchSteamOptions(string query, CancellationToken ct)
    {
        var list = new List<(string, string, string)>();
        var searched = await SteamIdResolver.SearchSteamAsync(query, ct);
        foreach (var r in searched) list.Add((r.AppId, r.Name, r.CapsuleUrl));
        var known = SteamMediaService.GetAlternativeMatches(_game.Name);
        foreach (var r in known)
            if (!list.Exists(x => x.Item1 == r.AppId)) list.Add((r.AppId, r.Name, r.CapsuleUrl));
        return list;
    }

    private async Task<List<(string Id, string Name, string ImageUrl)>> SearchIgdbOptions(string query, CancellationToken ct)
    {
        var list = new List<(string, string, string)>();
        foreach (var option in await RadialLauncher.App.CompositionRoot.Current.IgdbMediaService.SearchIdOptionsAsync(query, ct))
            list.Add((option.Id, option.Name, ""));
        return list;
    }

    private async Task<List<(string Id, string Name, string ImageUrl)>> SearchSgdbOptions(string query, CancellationToken ct)
    {
        var list = new List<(string, string, string)>();
        foreach (var option in await SteamGridDbService.SearchIdOptionsAsync(query, ct))
            list.Add((option.Id, option.Name, ""));
        return list;
    }

    private FrameworkElement CreateResultCard(string id, string name, string imageUrl)
    {
        var border = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(120, 30, 32, 48)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255)),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(10),
            Margin = new Thickness(0, 0, 0, 8),
            Padding = new Thickness(10),
            Cursor = Cursors.Hand
        };

        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(120) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        // Image (Steam only; IGDB/SteamGridDB ids have no thumbnail from the search endpoint)
        var imgBorder = new Border
        {
            Width = 120,
            Height = 56,
            CornerRadius = new CornerRadius(6),
            ClipToBounds = true,
            Background = new SolidColorBrush(Color.FromArgb(60, 0, 0, 0))
        };
        if (!string.IsNullOrWhiteSpace(imageUrl))
        {
            var img = new Image { Stretch = Stretch.UniformToFill };
            try
            {
                var bi = new BitmapImage();
                bi.BeginInit();
                bi.UriSource = new Uri(imageUrl);
                bi.DecodePixelWidth = 240;
                bi.CacheOption = BitmapCacheOption.OnLoad;
                bi.EndInit();
                img.Source = bi;
            }
            catch { }
            imgBorder.Child = img;
        }
        else
        {
            var kindLabel = new TextBlock
            {
                Text = _activeTab switch
                {
                    MatchKind.Igdb => "IGDB",
                    MatchKind.SteamGridDb => "SGDB",
                    _ => "Steam"
                },
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromArgb(160, 168, 85, 247))
            };
            imgBorder.Child = kindLabel;
        }
        Grid.SetColumn(imgBorder, 0);

        var infoStack = new StackPanel { Margin = new Thickness(14, 2, 8, 2), VerticalAlignment = VerticalAlignment.Center };
        infoStack.Children.Add(new TextBlock
        {
            Text = name,
            FontSize = 14,
            FontWeight = FontWeights.Bold,
            Foreground = Brushes.White,
            TextTrimming = TextTrimming.CharacterEllipsis
        });
        infoStack.Children.Add(new TextBlock
        {
            Text = $"{SourceLabel(_activeTab)} ID: {id}",
            FontSize = 11,
            Foreground = new SolidColorBrush(Color.FromArgb(200, 168, 85, 247)),
            Margin = new Thickness(0, 4, 0, 0)
        });
        Grid.SetColumn(infoStack, 1);

        var selectBtn = new Border
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 124, 58, 237)),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(14, 6, 14, 6),
            VerticalAlignment = VerticalAlignment.Center,
            Cursor = Cursors.Hand
        };
        selectBtn.Child = new TextBlock
        {
            Text = "Select",
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = Brushes.White
        };
        Grid.SetColumn(selectBtn, 2);

        grid.Children.Add(imgBorder);
        grid.Children.Add(infoStack);
        grid.Children.Add(selectBtn);
        border.Child = grid;

        border.MouseEnter += (s, e) =>
        {
            border.Background = new SolidColorBrush(Color.FromArgb(200, 45, 48, 70));
            border.BorderBrush = new SolidColorBrush(Color.FromArgb(180, 147, 51, 234));
        };
        border.MouseLeave += (s, e) =>
        {
            border.Background = new SolidColorBrush(Color.FromArgb(120, 30, 32, 48));
            border.BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255));
        };

        var kind = _activeTab;
        Action selectAction = () =>
        {
            SelectedMatch = new ManualMatch(kind, id, name);
            DialogResult = true;
            Close();
        };

        border.MouseLeftButtonUp += (s, e) => selectAction();
        selectBtn.MouseLeftButtonUp += (s, e) =>
        {
            e.Handled = true;
            selectAction();
        };

        return border;
    }
}
