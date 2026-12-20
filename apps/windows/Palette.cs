using System;
using System.Linq;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;
using Windows.UI.ViewManagement;

namespace XOpc;

public sealed partial class MainWindow
{
    private ContentDialog? activeForm;
    private static string NormalizeAppearance(string id) =>
        id is "dark" or "system" ? id : "light";

    private void ApplyAppearance(string id)
    {
        // Popups have their own visual root. Preview both without reopening the form.
        var mode = id switch
        {
            "dark" => ElementTheme.Dark,
            "system" => ElementTheme.Default,
            _ => ElementTheme.Light
        };
        Shell.RequestedTheme = mode;
        if (activeForm != null) activeForm.RequestedTheme = mode;
        ApplyTitleBarTheme();
    }

    private static Grid AppearancePicker(string selected, Action<string> preview)
    {
        var grid = new Grid { ColumnSpacing = 6 };
        (string Id, string Name)[] modes =
            [("light", "浅色"), ("dark", "深色"), ("system", "跟随系统")];
        void RefreshSelection()
        {
            var label = modes.First(mode => mode.Id == selected).Name;
            foreach (var button in grid.Children.OfType<Button>()) Mark(button, label);
        }
        foreach (var mode in modes)
        {
            var button = new Button
            {
                Content = mode.Name, HorizontalAlignment = HorizontalAlignment.Stretch,
                Padding = new Thickness(6, 8, 6, 8), MinHeight = 42
            };
            button.Click += (_, _) =>
            {
                selected = mode.Id;
                preview(selected);
                RefreshSelection();
            };
            Grid.SetColumn(button, grid.ColumnDefinitions.Count);
            grid.ColumnDefinitions.Add(new ColumnDefinition());
            grid.Children.Add(button);
        }
        RefreshSelection();
        return grid;
    }

    private record Palette(string Id, string Name, uint Light, uint Sample, uint Dark);
    private static readonly Palette[] Palettes =
    [
        new("ocean", "海蓝", 0x145AB6, 0x3987ED, 0x94C8FF),
        new("jade", "翡翠", 0x126353, 0x219A7A, 0x87DAB9),
        new("iris", "鸢紫", 0x6541B8, 0x916AE8, 0xC6AFFF),
        new("rose", "玫瑰", 0xA12B5A, 0xDB5989, 0xFFABC8),
        new("amber", "琥珀", 0x8C4D08, 0xD18A32, 0xFFCC86),
        new("graphite", "石墨", 0x434C5D, 0x748398, 0xC4CDDE)
    ];

    private static Palette PaletteFor(string id) => Palettes.FirstOrDefault(p => p.Id == id) ?? Palettes[0];
    private string previewTheme = "ocean";

    private static Color Rgb(uint rgb) => Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

    private static Color Blend(uint baseRgb, uint accent, double amount)
    {
        byte Channel(int shift) => (byte)Math.Round(
            ((baseRgb >> shift) & 255) * (1 - amount) + ((accent >> shift) & 255) * amount);
        return Color.FromArgb(255, Channel(16), Channel(8), Channel(0));
    }

    private void EffectsChanged(UISettings sender, object args) =>
        DispatcherQueue.TryEnqueue(() => ApplyPalette(previewTheme));

    private void ApplyTitleBarTheme()
    {
        if (!AppWindowTitleBar.IsCustomizationSupported()) return;

        var dark = Shell.ActualTheme == ElementTheme.Dark;
        var resources = (ResourceDictionary)Application.Current.Resources.ThemeDictionaries[dark ? "Default" : "Light"];
        Color BrushColor(string key) => ((SolidColorBrush)resources[key]).Color;

        var canvas = BrushColor("CanvasFill");
        var ink = BrushColor("Ink");
        var muted = BrushColor("MutedInk");
        var hover = BrushColor("ControlHover");
        var down = BrushColor("ControlDown");
        var titleBar = AppWindow.TitleBar;

        // Keep the native caption buttons and drag behavior, while using the
        // same surface tokens as the application canvas in every title-bar state.
        titleBar.BackgroundColor = canvas;
        titleBar.InactiveBackgroundColor = canvas;
        titleBar.ForegroundColor = ink;
        titleBar.InactiveForegroundColor = muted;
        titleBar.ButtonBackgroundColor = canvas;
        titleBar.ButtonInactiveBackgroundColor = canvas;
        titleBar.ButtonForegroundColor = ink;
        titleBar.ButtonInactiveForegroundColor = muted;
        titleBar.ButtonHoverBackgroundColor = hover;
        titleBar.ButtonHoverForegroundColor = ink;
        titleBar.ButtonPressedBackgroundColor = down;
        titleBar.ButtonPressedForegroundColor = ink;
    }

    // Updating shared brushes keeps open dialogs and row selections intact.
    // The HighContrast dictionary is left entirely under system control.
    private void ApplyPalette(string id)
    {
        var palette = PaletteFor(id);
        previewTheme = palette.Id;
        foreach (bool dark in new[] { false, true })
        {
            var resources = (ResourceDictionary)Application.Current.Resources.ThemeDictionaries[dark ? "Default" : "Light"];
            var accent = dark ? palette.Dark : palette.Light;
            uint neutral = dark ? 0x22242Bu : 0xFFFFFFu;
            void Tone(string key, double strength)
            {
                ((SolidColorBrush)resources[key]).Color = Blend(neutral, accent, strength);
            }
            void Glass(string key, double strength)
            {
                var brush = (AcrylicBrush)resources[key];
                brush.FallbackColor = brush.TintColor = Blend(neutral, accent, strength);
                brush.AlwaysUseFallback = !ui.AdvancedEffectsEnabled;
            }

            Tone("Pine", 1);
            Tone("ControlRest", .10);
            Tone("ControlHover", .15);
            Tone("ControlDown", .19);
            Tone("SelectedFill", .26);
            Tone("SelectedHover", .32);
            Tone("SelectedPressed", .38);
            Tone("TextControlBackgroundFocused", .17);
            Tone("ComboBoxItemBackgroundSelected", .26);
            Tone("ComboBoxBackgroundPressed", .19);
            Glass("RailGlass", dark ? .13 : .095);
            Glass("CardGlass", dark ? .055 : .025);
            Glass("ToolGlass", dark ? .095 : .055);
            Glass("PanelGlass", dark ? .065 : .04);
        }
        ApplyTitleBarTheme();
    }

    private static Grid PalettePicker(Palette selected, Action<Palette> preview)
    {
        var grid = new Grid { RowSpacing = 8, ColumnSpacing = 6 };
        for (int i = 0; i < 3; i++) grid.ColumnDefinitions.Add(new ColumnDefinition());
        for (int i = 0; i < 2; i++) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        void RefreshSelection()
        {
            foreach (var choice in grid.Children.OfType<Button>()) Mark(choice, selected.Name);
        }
        for (int i = 0; i < Palettes.Length; i++)
        {
            var color = Palettes[i];
            var chip = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            var dot = new Ellipse { Width = 21, Height = 21, VerticalAlignment = VerticalAlignment.Center,
                Fill = new SolidColorBrush(Rgb(color.Sample)) };
            chip.Children.Add(dot);
            chip.Children.Add(Label(color.Name, 14));
            var button = new Button { Tag = color.Name, Content = chip, MinHeight = 49,
                HorizontalAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(10, 8, 10, 8) };
            button.Click += (_, _) =>
            {
                selected = color;
                preview(color);
                RefreshSelection();
            };
            Grid.SetColumn(button, i % 3);
            Grid.SetRow(button, i / 3);
            grid.Children.Add(button);
        }
        RefreshSelection();
        return grid;
    }
}
