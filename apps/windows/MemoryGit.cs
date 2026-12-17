using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed record GitStatus(bool Initialized = false, string Branch = "", string Remote = "",
        string[]? Files = null, int Ahead = 0, int Behind = 0, string Token = "", string Message = "");

    private async void MemoryGit(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        if (root is not string workspace) return;
        var status = Label("", 14);
        var notice = Label("", 13);
        var files = ReadOnlyText("待提交文件", "");
        files.Visibility = Visibility.Collapsed;
        var remote = Field("远端仓库地址");
        remote.PlaceholderText = "HTTPS 或 SSH 地址，请勿填写密码或令牌";
        var controls = new StackPanel { Spacing = 8 };
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var confirmation = new StackPanel { Spacing = 8 };
        var refresh = ToolButton("刷新 Git 状态", RefreshGlyph);
        var init = new Button { Content = "初始化仓库" };
        var pull = new Button { Content = "拉取" };
        var push = new Button { Content = "提交并推送" };
        actions.Children.Add(refresh);
        actions.Children.Add(init);
        actions.Children.Add(pull);
        actions.Children.Add(push);
        controls.Children.Add(remote);
        controls.Children.Add(StaffChips(actions));
        GitStatus? plan = null;
        bool pending = false;
        bool Blocked() => Dirty || taskInProgress?.Invoke() == true || workspace != root;

        void ResetConfirmation()
        {
            confirmation.Children.Clear();
            actions.Visibility = Visibility.Visible;
            remote.IsReadOnly = false;
        }

        async Task RefreshStatus()
        {
            if (pending) return;
            pending = true;
            ResetConfirmation();
            plan = null;
            refresh.IsEnabled = pull.IsEnabled = push.IsEnabled = init.IsEnabled = false;
            remote.Visibility = init.Visibility = pull.Visibility = push.Visibility = Visibility.Collapsed;
            status.Text = "正在读取 Git 状态…";
            files.Text = "";
            try
            {
                var state = await Core.Read<GitStatus>(new { op = "memoryGit", action = "status", root = workspace }, null)
                    ?? throw new IOException("无法读取 Git 状态。");
                if (string.IsNullOrWhiteSpace(state.Token)) throw new IOException("状态不完整，请重新刷新。");
                plan = state;
                bool needsOrigin = !state.Initialized || string.IsNullOrWhiteSpace(state.Remote);
                if (!needsOrigin) remote.Text = "";
                init.Content = state.Initialized ? "设置远端" : "初始化仓库";
                remote.Visibility = init.Visibility = needsOrigin ? Visibility.Visible : Visibility.Collapsed;
                pull.Visibility = push.Visibility = needsOrigin ? Visibility.Collapsed : Visibility.Visible;
                status.Text = state.Initialized
                    ? $"分支　{state.Branch}\n远端　{state.Remote}\n本地领先 {state.Ahead} · 落后 {state.Behind}\n{state.Message}"
                    : $"此工作区尚未初始化 Git。{state.Message}";
                files.Visibility = state.Initialized ? Visibility.Visible : Visibility.Collapsed;
                files.Text = state.Files is { Length: > 0 } paths ? string.Join("\n", paths) : "暂无文件变更";
                if (Blocked()) status.Text += "\n请先保存记忆并等待运行中的任务结束，再进行同步。";
                if (!Blocked())
                {
                    init.IsEnabled = needsOrigin;
                    pull.IsEnabled = push.IsEnabled = !needsOrigin;
                }
            }
            catch (Exception ex) { status.Text = ex.Message; }
            finally { pending = false; refresh.IsEnabled = true; }
        }

        async Task Execute(string action, GitStatus approved, string url)
        {
            if (pending || plan != approved || Blocked() || url != remote.Text.Trim()) return;
            pending = true;
            plan = null;
            ResetConfirmation();
            controls.Visibility = Visibility.Collapsed;
            notice.Text = "正在执行 Git 操作…";
            try
            {
                object request = action == "init"
                    ? new { op = "memoryGit", action, root = workspace, token = approved.Token, remoteUrl = url }
                    : new { op = "memoryGit", action, root = workspace, token = approved.Token };
                var reply = await Core.Read<GitStatus>(request, null) ?? throw new IOException("未收到操作结果，请刷新核对。");
                notice.Text = "";
                ShowToast(string.IsNullOrWhiteSpace(reply.Message) ? "Git 操作完成" : reply.Message);
                if (action is "pull" or "init")
                {
                    var updated = await Core.Call<Note[]>(new { op = "load", root = workspace });
                    var current = await Core.Call<CompanyData>(new { op = "opc", action = "load", root = workspace }, "state");
                    if (Blocked()) throw new IOException("工作区已变化，请保存草稿后刷新记忆。");
                    company = current;
                    notes = updated;
                    if (opened is Note previous)
                    {
                        var latest = notes.FirstOrDefault(n => n.Path == previous.Path);
                        if (latest != null) ShowNote(latest);
                        else
                        {
                            opened = null;
                            Detail.Visibility = Visibility.Collapsed;
                            Hint.Visibility = Visibility.Visible;
                            Body.Text = Location.Text = snapshot = "";
                        }
                    }
                    if (project != null && !notes.Any(n => n.Project == project)) project = null;
                    Rebuild();
                }
            }
            catch (Exception ex) { notice.Text = ex.Message; }
            finally
            {
                pending = false;
                controls.Visibility = Visibility.Visible;
                await RefreshStatus();
            }
        }

        void Preview(string action, string label, string warning)
        {
            if (pending || plan is not { } approved || Blocked()) return;
            var url = remote.Text.Trim();
            if (action == "init" && url.Length == 0) { notice.Text = "请填写远端仓库地址。"; return; }
            notice.Text = "";
            ResetConfirmation();
            remote.IsReadOnly = true;
            actions.Visibility = Visibility.Collapsed;
            confirmation.Children.Add(Label(warning, 14));
            var confirm = new Button { Content = "确认" + label, Style = Skin("PrimaryAction") };
            confirm.Click += async (_, _) => await Execute(action, approved, url);
            confirmation.Children.Add(confirm);
            confirmation.Children.Add(ActionButton("取消", ResetConfirmation));
            confirmation.StartBringIntoView();
        }

        refresh.Click += async (_, _) => { notice.Text = ""; await RefreshStatus(); };
        init.Click += (_, _) =>
        {
            if (plan?.Initialized == true) Preview("init", "设置远端", "将上方地址添加为当前仓库的 origin，是否继续？");
            else Preview("init", "初始化", "在当前工作区初始化 Git 并设置上方远端地址，是否继续？");
        };
        pull.Click += (_, _) => Preview("pull", "拉取", "从上方远端拉取更新，将改变本机工作区文件。请确认已保存修改。");
        push.Click += (_, _) => Preview("push", "提交并推送", "将列出的文件变更和本地领先的提交推送到上方远端。请先核对内容和仓库访问权限。");
        var loading = RefreshStatus();
        await Form("Git 同步", "", [Label(workspace, 13),
            Label("同步仓库中的可见 Markdown 文件，含收件箱，不含 .xopc。建议使用私有仓库。", 13),
            status, files, controls, notice, confirmation], null, () => pending);
        await loading;
    });
}
