using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Media;
using Windows.UI.ViewManagement;

namespace XOpc;

public sealed partial class MainWindow
{
    private readonly UISettings ui = new();

    private static Style Skin(string key) => (Style)Application.Current.Resources[key];

    private void ConfigureGlass()
    {
        WatchFocus(Shell);
        // Only local surfaces receive acrylic. Never tint the canvas or editor.
        ui.AdvancedEffectsEnabledChanged += EffectsChanged;
        Closed += (_, _) => ui.AdvancedEffectsEnabledChanged -= EffectsChanged;
        Shell.Loaded += (_, _) => ChooseFolder.Focus(FocusState.Keyboard);
    }

    private static void Mark(Button button, string selected)
    {
        button.Tag ??= (string)button.Content;
        var title = (string)button.Tag;
        AutomationProperties.SetName(button, title);
        AutomationProperties.SetItemStatus(button, title == selected ? "已选中" : "");
        button.Style = Skin(title == selected ? "Chosen" : "Capsule");
        if (button.FocusState == FocusState.Keyboard)
            button.DispatcherQueue.TryEnqueue(() => SyncFocus(button));
    }

    // ItemClick can be cancelled by the unsaved-note dialog. Only flag the
    // actual project or open document, never a pending navigation target.
    private void PaintRow(ListViewItem container, object item)
    {
        bool current = item switch
        {
            Group group => group.Name == project,
            Row note => note.Location == opened?.Path,
            _ => false
        };
        var text = item is Row row ? row.Location : item.ToString();
        AutomationProperties.SetName(container, text ?? "");
        AutomationProperties.SetItemStatus(container, current ? "已选中" : "");
        ToolTipService.SetToolTip(container, text);
        container.Style = Skin(current ? "SelectedRow" : "MemoryRow");
        if (container.FocusState == FocusState.Keyboard)
            container.DispatcherQueue.TryEnqueue(() => SyncRowFocus(container));
    }

    private void RealizeRow(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (!args.InRecycleQueue && args.ItemContainer is ListViewItem row)
            PaintRow(row, args.Item);
    }

    private void PaintVisible(ListView list)
    {
        if (list.ItemsPanelRoot is not ItemsStackPanel panel) return;
        for (int i = Math.Max(panel.FirstCacheIndex, 0); i <= panel.LastCacheIndex && i < list.Items.Count; i++)
            if (list.ContainerFromIndex(i) is ListViewItem row) PaintRow(row, list.Items[i]);
    }

    private static void SyncRowFocus(ListViewItem item) =>
        VisualStateManager.GoToState(item, item.FocusState == FocusState.Keyboard
            ? "RowKeyFocus" : "RowKeyRest", false);

    private static void SyncFocus(Button button) =>
        VisualStateManager.GoToState(button, button.FocusState == FocusState.Keyboard
            ? "KeyFocus" : "KeyRest", false);

    private void WatchFocus(FrameworkElement view)
    {
        WatchPress(view);
        view.GotFocus += (_, args) =>
        {
            if (args.OriginalSource is Button button) SyncFocus(button);
            if (args.OriginalSource is ListViewItem row) SyncRowFocus(row);
        };
        view.LostFocus += (_, args) =>
        {
            if (args.OriginalSource is ListViewItem row)
                VisualStateManager.GoToState(row, "RowKeyRest", false);
            if (args.OriginalSource is Button button)
                VisualStateManager.GoToState(button, "KeyRest", false);
        };
    }
}
