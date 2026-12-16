using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace XOpc;

public sealed partial class MainWindow
{
    private const string RefreshGlyph = "\uE72C";
    private const string CopyGlyph = "\uE8C8";
    private const string SaveGlyph = "\uE74E";
    private const string EditGlyph = "\uE70F";
    private const string ViewGlyph = "\uE7B3";

    // FontIcon uses the Fluent symbol font and its platform fallback on Windows 10.
    private static Button ToolButton(string name, string glyph)
    {
        var button = new Button
        {
            Width = 40, Height = 40, Padding = new Thickness(0),
            HorizontalContentAlignment = HorizontalAlignment.Center,
            VerticalContentAlignment = VerticalAlignment.Center,
            Content = new FontIcon { Glyph = glyph, FontSize = 17 }
        };
        DescribeAction(button, name);
        return button;
    }

    private static void DescribeAction(Button button, string name)
    {
        AutomationProperties.SetName(button, name);
        ToolTipService.SetToolTip(button, name);
    }

    private static void ConfigureClear(TextBox input, Button clear)
    {
        AutomationProperties.SetName(input, input.PlaceholderText);
        input.Height = 40;
        input.VerticalContentAlignment = VerticalAlignment.Center;
        clear.IsEnabled = input.Text.Length > 0;
        input.TextChanged += (_, _) => clear.IsEnabled = input.Text.Length > 0;
        clear.Click += (_, _) =>
        {
            input.Text = "";
            input.Focus(FocusState.Keyboard);
        };
        // Keep a single clear action in a fixed slot regardless of focus.
        input.Loaded += (_, _) => HideBuiltInClear(input);
    }

    private static void HideBuiltInClear(DependencyObject element)
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(element); i++)
        {
            var child = VisualTreeHelper.GetChild(element, i);
            if (child is Button { Name: "DeleteButton" } native)
            {
                native.MinWidth = native.Width = native.MaxWidth = 0;
                native.IsTabStop = native.IsHitTestVisible = false;
                return;
            }
            HideBuiltInClear(child);
        }
    }

    private static Grid SearchBar(TextBox input)
    {
        var clear = ToolButton("清除搜索", "\uE711");
        ConfigureClear(input, clear);
        var bar = new Grid { ColumnSpacing = 6 };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(clear, 1);
        bar.Children.Add(input);
        bar.Children.Add(clear);
        return bar;
    }
}
