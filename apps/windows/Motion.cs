using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace XOpc;

public sealed partial class MainWindow
{
    // Keep the rail width aligned with the macOS sidebar while leaving the
    // content pane readable at the compact window size.
    private const double FullRail = 240;
    private readonly TranslateTransform officeSlide = new(), memorySlide = new();
    private readonly Stopwatch clock = Stopwatch.StartNew();
    private double offset = FullRail, start, started, duration;
    private bool rendering;
    private bool MotionAllowed => preferences.Motion && ui.AnimationsEnabled;

    private void ConfigureShell()
    {
        ReadPreferences();
        ApplyAppearance(preferences.Appearance);
        ApplyPalette(preferences.Theme);
        OfficeRail.RenderTransform = officeSlide;
        MemoryRail.RenderTransform = memorySlide;
        SetSidebar(false);
        Closed += (_, _) =>
        {
            CompositionTarget.Rendering -= Advance;
            running.Clear();
        };
    }

    private void Fold(object sender, RoutedEventArgs args)
    {
        if (busy) return;
        preferences = preferences with { Sidebar = !preferences.Sidebar };
        SetSidebar(true);
        SavePreferences();
    }

    private void SetSidebar(bool animated)
    {
        var help = preferences.Sidebar ? "收起侧栏" : "展开侧栏";
        ToolTipService.SetToolTip(RailToggle, help);
        AutomationProperties.SetName(RailToggle, help);
        // Capture the last actually presented frame before retargeting.
        start = offset;
        started = clock.Elapsed.TotalMilliseconds;
        var distance = Math.Abs(start - Target);
        duration = animated && MotionAllowed && distance > .1 ? 230 * Math.Sqrt(distance / FullRail) : 0;
        if (duration == 0) LayoutRail(Target);
        else Animate();
    }

    private double Target => preferences.Sidebar ? FullRail : 0;
    private void LayoutRail(double width)
    {
        ToolbarBrand.Visibility = width > 0 && root != null ? Visibility.Collapsed : Visibility.Visible;
        offset = width;
        officeSlide.X = memorySlide.X = width - FullRail;
        Office.ColumnDefinitions[0].Width = Workspace.ColumnDefinitions[0].Width = new GridLength(width);
        OfficeRail.Visibility = MemoryRail.Visibility = width > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void ShowMemory()
    {
        Breadcrumb.Text = "记忆";
        Enter(MemoryContent, 14);
        Query.Focus(FocusState.Programmatic);
    }

    private record Motion(double Started, double Milliseconds, double X, double Opacity, bool Reverse = false);

    private async Task Exit(FrameworkElement view, double distance)
    {
        if (!MotionAllowed || view.Visibility != Visibility.Visible) return;
        view.RenderTransform = new TranslateTransform();
        running[view] = new Motion(clock.Elapsed.TotalMilliseconds, 110, distance, .64, true);
        Animate();
        await Task.Delay(112);
        running.Remove(view);
        view.Opacity = 1;
        view.RenderTransform = new TranslateTransform();
    }
    private readonly Dictionary<FrameworkElement, Motion> running = new();

    private void Enter(FrameworkElement view, double distance)
    {
        if (!MotionAllowed) return;
        view.RenderTransform = new TranslateTransform { X = distance };
        view.Opacity = .68;
        running[view] = new Motion(clock.Elapsed.TotalMilliseconds, 175, distance, view.Opacity);
        Animate();
    }

    private void WatchPress(FrameworkElement rootView)
    {
        rootView.AddHandler(UIElement.PointerPressedEvent, new PointerEventHandler((_, args) =>
        {
            if (!MotionAllowed || args.OriginalSource is not DependencyObject hit) return;
            DependencyObject? item = hit;
            while (item is not null and not Button) item = VisualTreeHelper.GetParent(item);
            if (item is not Button button || !button.IsEnabled) return;
            button.Opacity = .68;
            running[button] = new Motion(clock.Elapsed.TotalMilliseconds, 145, 0, button.Opacity);
            Animate();
        }), true);
    }

    private void Animate()
    {
        if (rendering) return;
        rendering = true;
        CompositionTarget.Rendering += Advance;
    }

    private void Advance(object? sender, object args)
    {
        var now = clock.Elapsed.TotalMilliseconds;
        var enabled = MotionAllowed;
        double Remaining(double since, double ms) =>
            enabled ? Math.Pow(Math.Clamp(1 - (now - since) / ms, 0, 1), 3) : 0;
        if (duration > 0)
        {
            double rest = Remaining(started, duration);
            LayoutRail(Target + (start - Target) * rest);
            if (rest == 0) duration = 0;
        }
        foreach (var (view, motion) in running)
        {
            double rest = Remaining(motion.Started, motion.Milliseconds);
            var factor = motion.Reverse ? 1 - rest : rest;
            view.Opacity = 1 + (motion.Opacity - 1) * factor;
            if (motion.X != 0 && view.RenderTransform is TranslateTransform slide)
                slide.X = motion.X * factor;
            if (rest == 0) running.Remove(view);
        }
        if (duration == 0 && running.Count == 0)
        {
            CompositionTarget.Rendering -= Advance;
            rendering = false;
        }
    }
}
