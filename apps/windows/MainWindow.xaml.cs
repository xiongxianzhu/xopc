using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Storage.Pickers;
using Windows.System;

namespace XOpc;

public sealed partial class MainWindow : Window
{
    private static Mutex? instanceMutex;
    internal bool IsPrimaryInstance { get; }
    private string? root, project;
    private Note[] notes = [];
    private Note? opened;
    private bool busy, closing, pickingFolder;
    private Func<bool>? taskInProgress;
    private int generation;
    private readonly System.Threading.SemaphoreSlim searchQueue = new(1);
    private string snapshot = "";
    private bool Dirty => Detail.Visibility == Visibility.Visible &&
        (opened == null ? Body.Text.Length + Location.Text.Length > 0 : snapshot != Body.Text);

    public MainWindow()
    {
        bool created;
        instanceMutex = new Mutex(true, "xopc", out created);
        IsPrimaryInstance = created;
        if (!created) return;

        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(TitleBarDragRegion);
        ConfigureClear(Query, ClearQuery);
        ConfigureGlass();
        ConfigureShell();
        ObserveInbox();
        Shell.Loaded += RestoreWorkspace;
        ConfigureTray();
        AppWindow.Closing += (_, e) =>
        {
            if (closing) return;
            e.Cancel = true;
            if (!preferences.CloseToTray) RequestExit();
            // Hiding keeps the execution form and its scheduler alive. Other dialogs
            // and the native folder picker need a visible owner for user input.
            else if (pickingFolder || (activeForm != null && taskInProgress?.Invoke() != true)) return;
            else if (!HideToTray()) Message.Text = "无法添加托盘图标。可在设置中将关闭窗口改为退出应用。";
        };
        Closed += (_, _) =>
        {
            instanceMutex?.ReleaseMutex();
            instanceMutex?.Dispose();
            instanceMutex = null;
        };
    }

    private void RequestExit()
    {
        if (busy || closing) return;
        _ = Run(async () =>
        {
            if (!await CanLeave()) return;
            DispatcherQueue.TryEnqueue(() =>
            {
                if (busy || closing) return;
                closing = true;
                Close();
            });
        });
    }

    private void ExitFromMenu(object sender, RoutedEventArgs args) => RequestExit();

    private async void RestoreWorkspace(object sender, RoutedEventArgs args)
    {
        Shell.Loaded -= RestoreWorkspace;
        var requested = Environment.GetCommandLineArgs().Skip(1).FirstOrDefault(arg => !arg.StartsWith('-'));
        var path = requested ?? preferences.LastWorkspace;
        if (string.IsNullOrWhiteSpace(path)) return;
        await Run(async () =>
        {
            try
            {
                await Load(Path.GetFullPath(path));
            }
            catch (Exception ex)
            {
                Message.Text = $"无法打开工作区，请重新选择文件夹。{ex.Message}";
            }
        });
        if (root == null) ChooseFolder.Focus(FocusState.Keyboard);
    }

    private async Task Run(Func<Task> action)
    {
        if (busy) return;
        busy = true;
        Office.IsHitTestVisible = Welcome.IsHitTestVisible = Workspace.IsHitTestVisible = false;
        Body.IsReadOnly = Location.IsReadOnly = true;
        Message.Text = "";
        try { await action(); }
        catch (Exception ex) { Message.Text = ex.Message; }
        finally
        {
            Office.IsHitTestVisible = Welcome.IsHitTestVisible = Workspace.IsHitTestVisible = true;
            Body.IsReadOnly = false;
            Location.IsReadOnly = opened != null;
            busy = false;
            UpdateState();
            CheckInboxWhenIdle();
            RefreshTasksIfChanged();
        }
    }

    private async Task<bool> CanLeave()
    {
        if (!Dirty) return true;
        var dialog = new ContentDialog
        {
            XamlRoot = Shell.XamlRoot, RequestedTheme = Shell.RequestedTheme, Style = Skin("DialogGlass"), Title = "要保存修改吗？",
            Content = "放弃后无法恢复当前草稿。", PrimaryButtonText = "保存",
            SecondaryButtonText = "放弃修改", CloseButtonText = "取消"
        };
        WatchFocus(dialog);
        ContentDialogResult answer;
        activeForm = dialog;
        try { answer = await dialog.ShowAsync(); }
        finally { activeForm = null; }
        if (answer == ContentDialogResult.Primary) await Save();
        return answer != ContentDialogResult.None;
    }

    private async void Pick(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        var picker = new FolderPicker();
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        Windows.Storage.StorageFolder? folder;
        pickingFolder = true;
        try { folder = await picker.PickSingleFolderAsync(); }
        finally { pickingFolder = false; }
        if (folder != null && await CanLeave()) await Load(folder.Path);
    });

    private async void Refresh(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        if (root != null && await CanLeave()) await Load(root);
    });

    // Memory refresh deliberately avoids reloading the company document. This
    // keeps the selected project, query and editor state aligned with macOS.
    private async void RefreshMemoryClick(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        if (root == null || !await CanLeave()) return;

        var selectedPath = opened?.Path;
        var selectedProject = project;
        var query = Query.Text;
        var loaded = await Core.Call<Note[]>(new { op = "load", root });

        notes = loaded;
        project = selectedProject;
        Query.Text = query;
        Rebuild(true);
        Search(true);

        if (selectedPath != null && notes.FirstOrDefault(note => note.Path == selectedPath) is Note current)
            ShowNote(current);

        ShowToast("已刷新记忆");
    });

    private async Task Load(string path)
    {
        Message.Text = "正在读取公司与记忆库…";
        var loaded = await Core.Call<Note[]>(new { op = "load", root = path });
        var state = await Core.Call<CompanyData>(new { op = "opc", root = path, action = "load", version = 0 }, "state");
        bool stay = Workspace.Visibility == Visibility.Visible && root == path;
        staffScope = StaffScope.All;
        staffCategory = "";
        staffQuery = "";
        company = state;
        workspaceEpoch++;
        inboxPending = false;
        root = path;
        LayoutRail(offset);
        notes = loaded;
        project = null;
        Query.Text = "";
        Vault.Text = new DirectoryInfo(path).Name;
        ToolTipService.SetToolTip(Vault, path);
        Welcome.Visibility = Visibility.Collapsed;
        RailToggle.Visibility = Visibility.Visible;
        Workspace.Visibility = stay ? Visibility.Visible : Visibility.Collapsed;
        Office.Visibility = stay ? Visibility.Collapsed : Visibility.Visible;
        FolderLabel.Text = Vault.Text;
        ToolTipService.SetToolTip(FolderLabel, path);
        Page("工作台");
        if (stay) ShowMemory();
        Detail.Visibility = Visibility.Collapsed;
        Hint.Visibility = Visibility.Visible;
        opened = null;
        Body.Text = Location.Text = "";
        Message.Text = "";
        Rebuild();
        if (preferences.LastWorkspace != path)
        {
            preferences = preferences with { LastWorkspace = path };
            SavePreferences();
        }
    }

    public sealed record Group(string? Name, int Count)
    {
        public string Title => Name switch { null => "全部记忆", "" => "根目录", _ => Name };
        public string Glyph => Name switch { null => "\uE8F1", "" => "\uE80F", _ => "\uE8B7" };
        public string Total => Count.ToString();
        public override string ToString() => $"{Title}    {Count}";
    }

    private void Rebuild(bool preserveView = false)
    {
        Projects.ItemsSource = notes.GroupBy(n => n.Project).OrderBy(g => g.Key)
            .Select(g => new Group(g.Key, g.Count())).Prepend(new Group(null, notes.Length)).ToArray();
        if (!preserveView || project == null || project == InboxName) Search(preserveView);
    }

    private void Filter(object sender, ItemClickEventArgs args)
    {
        if (busy) return;
        project = ((Group)args.ClickedItem).Name;
        PaintVisible(Projects);
        Search();
    }

    private void QueryChanged(object sender, TextChangedEventArgs args)
    {
        if (root != null) Search();
    }

    private async void Search(bool preserveView = false)
    {
        int seq = ++generation;
        var query = Query.Text.Trim();
        if (!preserveView)
        {
            Results.ItemsSource = null;
            Summary.Text = "正在筛选…";
        }
        try
        {
            await Task.Delay(155);
            if (seq != generation) return;
            await searchQueue.WaitAsync();
            Note[] matches;
            try
            {
                if (seq != generation) return;
                matches = await Core.Call<Note[]>(new { op = "search", notes, query, project });
            }
            finally { searchQueue.Release(); }
            if (seq != generation) return;
            Results.ItemsSource = matches.Select(n => new Row(n, query)).ToArray();
            Summary.Text = notes.Length == 0 ? "这里还没有 Markdown 笔记，点击 ＋ 新建" :
                $"{new Group(project, matches.Length)}" + (matches.Length == 0 ? " · 无匹配" : "");
        }
        catch (Exception ex) { if (seq == generation) Summary.Text = ex.Message; }
    }

    private async void Open(object sender, ItemClickEventArgs args) => await Run(async () =>
    {
        var path = ((Row)args.ClickedItem).Location;
        if (await CanLeave()) ShowNote(notes.First(n => n.Path == path));
    });

    private void ShowNote(Note? note)
    {
        opened = note;
        PaintVisible(Results);
        Location.Text = note?.Path ?? "";
        Body.Text = note?.Content ?? "";
        snapshot = Body.Text;
        Detail.Visibility = Visibility.Visible;
        Enter(Detail, 20);
        Hint.Visibility = Visibility.Collapsed;
        ToolTipService.SetToolTip(Location, note?.Path);
    }

    private async void New(object sender, RoutedEventArgs? args)
    {
        if (root == null || busy) return;
        await Run(async () => { if (await CanLeave()) ShowNote(null); });
        if (opened == null) Location.Focus(FocusState.Programmatic);
    }

    private async Task Save()
    {
        if (!Dirty) return;
        var path = opened?.Path ?? Location.Text.Trim().Replace('\\', '/');
        if (string.IsNullOrWhiteSpace(Path.GetFileNameWithoutExtension(path)) ||
            Path.GetFileName(path).Equals(".md", StringComparison.OrdinalIgnoreCase))
            throw new IOException("请输入文件名");
        if (!path.EndsWith(".md", StringComparison.OrdinalIgnoreCase)) path += ".md";
        var original = opened?.Content;
        var newline = original?.Contains("\r\n") == true ? "\r\n" : "\n";
        var content = Body.Text.Replace("\r\n", "\n").Replace('\r', '\n').Replace("\n", newline);
        State.Text = "保存中…";
        var saved = await Core.Call<Note>(new { op = "save", root, path, content, original }, "note");
        notes = notes.Where(n => n.Path != saved.Path).Append(saved).OrderBy(n => n.Path).ToArray();
        ShowNote(saved);
        Rebuild();
        ShowToast("已保存记忆");
    }

    private async void SaveClick(object sender, RoutedEventArgs args) => await Run(Save);

    private void Changed(object sender, TextChangedEventArgs args)
    {
        if (State != null && Body != null && SaveButton != null && !busy) UpdateState();
    }

    private void UpdateState()
    {
        State.Text = Dirty ? "未保存" : opened == null ? "新记忆" : "已保存";
        SaveButton.IsEnabled = Dirty;
    }

    private void Shortcut(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (busy || root == null || Workspace.Visibility != Visibility.Visible) return;
        args.Handled = true;
        switch (sender.Key)
        {
            case VirtualKey.S: _ = Run(Save); break;
            case VirtualKey.N: New(this, null); break;
            case VirtualKey.F: Query.Focus(FocusState.Keyboard); Query.SelectAll(); break;
        }
    }
}

public sealed class Row
{
    public string Title { get; }
    public string Location { get; }
    public string Preview { get; }

    internal Row(Note note, string term)
    {
        Title = Path.GetFileNameWithoutExtension(note.Path);
        Location = note.Path;
        int start = Math.Max(note.Content.IndexOf(term, StringComparison.OrdinalIgnoreCase) - 12, 0);
        Preview = note.Content.Substring(start, Math.Min(100, note.Content.Length - start))
            .ReplaceLineEndings(" ").Trim();
    }
}
