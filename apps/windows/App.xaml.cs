using Microsoft.UI.Xaml;

namespace XOpc;

public partial class App : Application
{
    private MainWindow? window;
    public App() => InitializeComponent();
    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        window = new MainWindow();
        if (!window.IsPrimaryInstance)
        {
            window = null;
            return;
        }
        window.Activate();
    }
}
