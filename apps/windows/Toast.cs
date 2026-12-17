using System;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    // A Canvas contributes no desired size, even when the dialog is content-sized.
    private Canvas? dialogToasts;
    private Border? toast;

    private static void PlaceToast(Canvas layer, Border bubble)
    {
        bubble.MaxWidth = Math.Clamp(layer.ActualWidth - 24, 1, 480);
        Canvas.SetLeft(bubble, Math.Max(0, (layer.ActualWidth - bubble.ActualWidth) / 2));
        Canvas.SetTop(bubble, Math.Max(0, layer.ActualHeight - bubble.ActualHeight - 14));
    }

    private void AttachToast(Canvas layer)
    {
        if (toast == null) return;
        if (toast.Parent is Canvas old) old.Children.Remove(toast);
        layer.Children.Add(toast);
        PlaceToast(layer, toast);
    }

    private void ResizeToasts(object sender, SizeChangedEventArgs args)
    {
        if (toast?.Parent is Canvas layer) PlaceToast(layer, toast);
    }

    private async void ShowToast(string text)
    {
        if (closing) return;
        if (toast?.Parent is Canvas old) old.Children.Remove(toast);
        var label = Label(text, 14);
        label.Style = Skin("ToastText");
        var bubble = new Border { Style = Skin("ToastBubble"), Child = label, IsHitTestVisible = false };
        bubble.SizeChanged += ResizeToasts;
        toast = bubble;
        AttachToast(dialogToasts ?? WindowToasts);
        await Task.Delay(TimeSpan.FromSeconds(3));
        // Compare instances, not text. Repeated identical notices get a full interval.
        if (closing || toast != bubble) return;
        if (bubble.Parent is Canvas layer) layer.Children.Remove(bubble);
        toast = null;
    }
}
