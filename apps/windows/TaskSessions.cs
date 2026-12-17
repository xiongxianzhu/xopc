using System;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed record ExecutionReply(string Result, string? SessionError, string? ThreadId)
    {
        public string Warning => SessionError == null ? "" : "草稿已保留，关联会话失败。" + SessionError
            + (Guid.TryParseExact(ThreadId, "D", out var id) && id != Guid.Empty ? $"  codex resume -C . {id:D}" : "");
    }

    private sealed record TaskSession(string ThreadId, string Title, string EmployeeId, string Kind);

    private StackPanel SessionHistory(Assignment task, out Action reload)
    {
        var workspace = root;
        var section = new StackPanel { Spacing = 6 };
        if (task.Status != "accepted")
            section.Children.Add(Label(preferences.Ephemeral
                ? "临时会话 · 本次执行不保留可继续的会话，已有会话及运行记录不受影响。"
                : "持久会话 · ChatGPT 在本机保留指令和结果，工作区保存会话关联。可在设置中切换为临时会话。", 13));
        var list = new StackPanel { Spacing = 10 };
        var refresh = ToolButton("刷新关联会话", RefreshGlyph);
        var body = new StackPanel { Spacing = 8 };
        body.Children.Add(refresh);
        body.Children.Add(list);
        var history = new Expander
        {
            Header = "关联会话 · 最新在前", Content = body, BorderThickness = new Thickness(0),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch
        };
        section.Children.Add(history);
        bool refreshPending = false;
        async Task Load()
        {
            if (workspace != root) return;
            if (!refresh.IsEnabled) { refreshPending = true; return; }
            refreshPending = false;
            refresh.IsEnabled = false;
            list.Children.Clear();
            list.Children.Add(Label("正在读取会话…", 13));
            try
            {
                var sessions = await Core.Call<TaskSession[]>(new { op = "sessions", root = workspace, id = task.Id }, "sessions");
                if (workspace != root) return;
                list.Children.Clear();
                history.Header = $"关联会话 · {sessions.Length}";
                list.Children.Add(Label(sessions.Length == 0 ? "暂无关联会话。仅显示此任务在本机保留的 ChatGPT 会话。"
                    : "最新会话在前。续聊不会自动写回任务，重新执行会创建新会话。", 13));
                foreach (var item in sessions)
                {
                    if (!Guid.TryParseExact(item.ThreadId, "D", out var id) || id == Guid.Empty)
                    {
                        list.Children.Add(Label("会话编号无效，无法打开。", 13));
                        continue;
                    }
                    var source = item.Kind switch
                    {
                        "employee" => task.Handoffs?.FirstOrDefault(h => h.EmployeeId == item.EmployeeId)?.Name ?? item.EmployeeId,
                        "summary" => "经验总结",
                        _ => "整单"
                    };
                    var title = string.IsNullOrWhiteSpace(item.Title) ? source : item.Title;
                    list.Children.Add(Label($"{title} · {item.ThreadId[^8..]}"));
                    var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    var open = new Button { Content = "继续对话" };
                    var copy = ToolButton("复制恢复命令", CopyGlyph);
                    var status = Label("", 13);
                    open.Click += async (_, _) =>
                    {
                        open.IsEnabled = false;
                        status.Text = "无法打开 ChatGPT 时，可复制恢复命令在终端运行。";
                        try
                        {
                            if (await Launcher.LaunchUriAsync(new Uri($"codex://threads/{id:D}"))) status.Text = "";
                        }
                        catch (Exception ex) { status.Text += " " + ex.Message; }
                        finally { open.IsEnabled = true; }
                    };
                    copy.Click += (_, _) =>
                    {
                        try
                        {
                            var data = new DataPackage();
                            data.SetText($"codex resume -C . {id:D}");
                            Clipboard.SetContent(data);
                            status.Text = "";
                            ShowToast("已复制恢复命令，可在终端运行");
                        }
                        catch (Exception ex) { status.Text = ex.Message; }
                    };
                    actions.Children.Add(open);
                    actions.Children.Add(copy);
                    list.Children.Add(actions);
                    list.Children.Add(status);
                }
            }
            catch (Exception ex)
            {
                list.Children.Clear();
                list.Children.Add(Label("无法读取会话。" + ex.Message, 13));
            }
            finally { refresh.IsEnabled = true; }
            if (refreshPending && history.IsExpanded) await Load();
        }
        history.Expanding += async (_, _) => await Load();
        refresh.Click += async (_, _) => await Load();
        reload = () => { if (history.IsExpanded) _ = Load(); };
        return section;
    }
}
