#nullable enable
using System;
using System.Windows.Input;

namespace RadialLauncher.App.Views;

/// <summary>Encapsulates keyboard navigation, shortcut keys, and cycling for RadialWindow.</summary>
public class RadialKeyboardHandler
{
    private readonly Func<bool> _isClosing;
    private readonly Func<bool> _hasHistory;
    private readonly Action _goBack;
    private readonly Action _closeWheel;
    private readonly Func<int> _getHover;
    private readonly Action<int> _launchSlice;
    private readonly Func<string?> _getCenter;
    private readonly Action _openGamble;
    private readonly Action _toggleOrder;
    private readonly Action _openWrapped;
    private readonly Action _openTimeline;
    private readonly Action _startPtt;
    private readonly Action<int> _cycleSlice;
    private readonly Func<int> _getPageCount;
    private readonly Func<int> _getCurrentPage;
    private readonly Action<int> _setPage;
    private readonly Func<int> _getCurrentPageSliceCount;
    private readonly Action<int>? _cycleCollection;
    private readonly Action? _spinWheel;

    public RadialKeyboardHandler(
        Func<bool> isClosing,
        Func<bool> hasHistory,
        Action goBack,
        Action closeWheel,
        Func<int> getHover,
        Action<int> launchSlice,
        Func<string?> getCenter,
        Action openGamble,
        Action toggleOrder,
        Action openWrapped,
        Action openTimeline,
        Action startPtt,
        Action<int> cycleSlice,
        Func<int> getPageCount,
        Func<int> getCurrentPage,
        Action<int> setPage,
        Func<int> getCurrentPageSliceCount,
        Action<int>? cycleCollection = null,
        Action? spinWheel = null)
    {
        _isClosing = isClosing;
        _hasHistory = hasHistory;
        _goBack = goBack;
        _closeWheel = closeWheel;
        _getHover = getHover;
        _launchSlice = launchSlice;
        _getCenter = getCenter;
        _openGamble = openGamble;
        _toggleOrder = toggleOrder;
        _openWrapped = openWrapped;
        _openTimeline = openTimeline;
        _startPtt = startPtt;
        _cycleSlice = cycleSlice;
        _getPageCount = getPageCount;
        _getCurrentPage = getCurrentPage;
        _setPage = setPage;
        _getCurrentPageSliceCount = getCurrentPageSliceCount;
        _cycleCollection = cycleCollection;
        _spinWheel = spinWheel;
    }

    public void HandleKeyDown(KeyEventArgs e)
    {
        if (_isClosing()) return;
        Key k = e.Key;
        switch (k)
        {
            case Key.Escape:
                if (_hasHistory()) _goBack();
                else _closeWheel();
                e.Handled = true;
                break;

            case Key.Back:
                if (_hasHistory()) { _goBack(); e.Handled = true; }
                break;

            case Key.Enter:
                int hover = _getHover();
                if (hover >= 0) { _launchSlice(hover); e.Handled = true; }
                break;

            case Key.G:
            case Key.Space:
                if ((_getCenter() ?? "") == "gamble") { _openGamble(); e.Handled = true; }
                break;

            case Key.C:
                _toggleOrder(); e.Handled = true; break;

            case Key.W:
                _openWrapped(); e.Handled = true; break;

            case Key.T:
                _openTimeline(); e.Handled = true; break;

            case Key.V:
                _startPtt(); e.Handled = true; break;

            case Key.Left:
                _cycleSlice(-1);
                e.Handled = true;
                break;

            case Key.Right:
                _cycleSlice(1);
                e.Handled = true;
                break;

            case Key.PageDown:
                if (_getPageCount() > 1) { _setPage(_getCurrentPage() + 1); e.Handled = true; }
                break;

            case Key.PageUp:
                if (_getPageCount() > 1) { _setPage(_getCurrentPage() - 1); e.Handled = true; }
                break;

            case Key.Tab:
                if (_cycleCollection != null)
                {
                    int dir = (Keyboard.Modifiers & ModifierKeys.Shift) != 0 ? -1 : 1;
                    _cycleCollection(dir);
                    e.Handled = true;
                }
                break;

            case Key.Q:
                if (_cycleCollection != null) { _cycleCollection(-1); e.Handled = true; }
                break;

            case Key.E:
                if (_cycleCollection != null) { _cycleCollection(1); e.Handled = true; }
                break;

            case Key.S:
                if (_spinWheel != null) { _spinWheel(); e.Handled = true; }
                break;
        }

        int count = _getCurrentPageSliceCount();
        if (k >= Key.D1 && k <= Key.D9)
        {
            int idx = (int)(k - Key.D1);
            if (idx < count) { _launchSlice(idx); e.Handled = true; }
        }
        else if (k >= Key.NumPad1 && k <= Key.NumPad9)
        {
            int idx = (int)(k - Key.NumPad1);
            if (idx < count) { _launchSlice(idx); e.Handled = true; }
        }
    }
}
