#nullable enable
using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;

namespace RadialLauncher.App.Views;

/// <summary>
/// Manages double-buffered background image layers with smooth crossfade animations
/// and dominant color vignette overlays.
/// </summary>
public class BackgroundTransitionManager
{
    public Image PrimaryImage { get; }
    public Image SecondaryImage { get; }
    public Border Overlay { get; }

    private bool _isPrimaryActive;
    private string? _currentBgUrl;

    public BackgroundTransitionManager()
    {
        PrimaryImage = new Image
        {
            Stretch = Stretch.UniformToFill,
            Opacity = 1,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch
        };

        SecondaryImage = new Image
        {
            Stretch = Stretch.UniformToFill,
            Opacity = 0,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch
        };

        Overlay = new Border();
        var readabilityGradient = new LinearGradientBrush
        {
            StartPoint = new Point(0, 0),
            EndPoint = new Point(1, 0)
        };
        readabilityGradient.GradientStops.Add(new GradientStop(Color.FromArgb(64, 0, 0, 0), 0.0));
        readabilityGradient.GradientStops.Add(new GradientStop(Color.FromArgb(140, 0, 0, 0), 0.22));
        readabilityGradient.GradientStops.Add(new GradientStop(Color.FromArgb(140, 0, 0, 0), 0.78));
        readabilityGradient.GradientStops.Add(new GradientStop(Color.FromArgb(64, 0, 0, 0), 1.0));
        Overlay.Background = readabilityGradient;
    }

    public void ApplyCrossfade(string? url, Panel root, bool panoramic = false, string? dominantColor = null)
    {
        if (string.IsNullOrEmpty(url) || url == _currentBgUrl) return;
        _currentBgUrl = url;

        try
        {
            Uri uri;
            if (url.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
                url.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            {
                uri = new Uri(url, UriKind.Absolute);
            }
            else
            {
                var fi = new FileInfo(url);
                if (!fi.Exists) return;
                uri = new Uri(fi.FullName);
            }

            var bmp = new BitmapImage();
            bmp.BeginInit();
            bmp.UriSource = uri;
            bmp.CacheOption = BitmapCacheOption.OnLoad;
            bmp.EndInit();
            bmp.Freeze();

            root.Background = BuildBackgroundGradient(ParseColor(dominantColor));
            DoApplyCrossfade(bmp, panoramic);
        }
        catch { }
    }

    public void DoApplyCrossfade(BitmapSource bmp, bool panoramic)
    {
        Image incoming = _isPrimaryActive ? SecondaryImage : PrimaryImage;
        Image outgoing = _isPrimaryActive ? PrimaryImage : SecondaryImage;

        incoming.Stretch = panoramic ? Stretch.Uniform : Stretch.UniformToFill;
        incoming.Source = bmp;

        var fadeIn = new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(420))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };
        var fadeOut = new DoubleAnimation(1.0, 0.0, TimeSpan.FromMilliseconds(420))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };

        incoming.BeginAnimation(UIElement.OpacityProperty, fadeIn);
        outgoing.BeginAnimation(UIElement.OpacityProperty, fadeOut);

        _isPrimaryActive = !_isPrimaryActive;
    }

    public static Brush BuildBackgroundGradient(Color dominant)
    {
        Color edge = Color.FromArgb(255,
            (byte)(dominant.R * 0.28), (byte)(dominant.G * 0.28), (byte)(dominant.B * 0.28));
        var gradient = new LinearGradientBrush
        {
            StartPoint = new Point(0, 0),
            EndPoint = new Point(1, 1)
        };
        gradient.GradientStops.Add(new GradientStop(edge, 0));
        gradient.GradientStops.Add(new GradientStop(dominant, 0.5));
        gradient.GradientStops.Add(new GradientStop(edge, 1));
        return gradient;
    }

    public static Color ParseColor(string? value)
    {
        try
        {
            if (!string.IsNullOrWhiteSpace(value))
                return (Color)ColorConverter.ConvertFromString(value);
        }
        catch { }
        return Color.FromRgb(25, 22, 36);
    }
}
