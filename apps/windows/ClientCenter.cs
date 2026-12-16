using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed record ClientInfo(string Id = "", string Name = "", bool Installed = false,
        string Evidence = "", string Path = "", bool Automatic = false, bool Native = false,
        string Status = "", bool Managed = false, string DisconnectToken = "");
    private sealed record ClientReply(ClientInfo[]? Clients = null, string Message = "",
        string Token = "", string Summary = "");
    private sealed record ClientRequest(string Action, string Root, string Client = "",
        string Project = "", bool Writable = false, bool Native = false, string Token = "")
    {
        public string Op => "clients";
    }

    private string StaffProfile(Staff staff)
    {
        var skills = (company.Skills ?? []).Where(s => staff.SkillIds?.Contains(s.Id) == true);
        return $"{staff.Name} · {staff.Role}\n{staff.Bio}\n{staff.Prompt}\n" +
            string.Join("\n", skills.Select(s => $"{s.Name}\n{s.Prompt}"));
    }

    private void AddEmployeeExport(StackPanel manual)
    {
        if (company.Employees.Length == 0) return;
        var employees = new ComboBox { Header = "员工资料 · 待手动导入", HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var e in company.Employees) employees.Items.Add($"{e.Name} · {e.Role} · {e.Id}");
        var card = ReadOnlyText("角色说明与技能", "");
        var copy = ToolButton("复制员工资料", CopyGlyph);
        var notice = Label("", 13);
        employees.SelectionChanged += (_, _) =>
        {
            if (employees.SelectedIndex < 0) return;
            card.Text = StaffProfile(company.Employees[employees.SelectedIndex]);
            notice.Text = "检查敏感内容后复制到客户端的自定义角色说明，核对权限后由你手动保存。";
        };
        employees.SelectedIndex = 0;
        copy.Click += (_, _) =>
        {
            try
            {
                var data = new DataPackage();
                data.SetText(card.Text);
                Clipboard.SetContent(data);
                notice.Text = "已复制，仍需在客户端导入。";
            }
            catch (Exception ex) { notice.Text = ex.Message; }
        };
        manual.Children.Add(employees);
        manual.Children.Add(card);
        manual.Children.Add(copy);
        manual.Children.Add(notice);
    }

    private sealed class ClientCenter(MainWindow owner, string workspace, Func<string> project, Func<bool> writable)
    {
        private readonly StackPanel list = new() { Spacing = 12 };
        private readonly TextBlock progress = Label("", 13);
        private readonly Button rescan = ToolButton("重新扫描客户端", RefreshGlyph);
        private readonly Dictionary<string, string> checks = new();
        private readonly Dictionary<string, string> changes = new();
        private readonly StackPanel controls = new() { Spacing = 10 };
        private StackPanel? confirmation;
        private bool pending;
        private int revision;

        internal async Task Show(List<UIElement> options, Expander? manual)
        {
            foreach (var option in options) controls.Children.Add(option);
            var top = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            top.Children.Add(rescan);
            top.Children.Add(Label("本机客户端 · 只读扫描", 18));
            rescan.Click += async (_, _) => await Guard(progress, Scan);
            var fields = new List<UIElement> { top, progress, controls };
            if (manual != null) fields.Add(manual);
            fields.Add(list);
            var scan = Guard(progress, Scan);
            await owner.Form("接入 AI 工具", "", fields.ToArray(), null, () => pending);
            await scan;
        }

        public void Invalidate()
        {
            revision++;
            confirmation?.Children.Clear();
            confirmation = null;
        }

        private async Task Guard(TextBlock status, Func<Task> action)
        {
            if (pending) return;
            pending = true;
            rescan.IsEnabled = controls.IsHitTestVisible = list.IsHitTestVisible = false;
            try { await action(); }
            catch (Exception ex) { status.Text = ex.Message; }
            finally
            {
                rescan.IsEnabled = controls.IsHitTestVisible = list.IsHitTestVisible = true;
                pending = false;
            }
        }

        private async Task Scan()
        {
            Invalidate();
            list.Children.Clear();
            progress.Text = "扫描中…";
            var reply = await Core.Read<ClientReply>(new ClientRequest("scan", workspace), null)
                ?? throw new IOException("无法读取扫描结果。");
            var clients = reply.Clients ?? [];
            progress.Text = $"发现 {clients.Count(c => c.Installed)} 个客户端。{reply.Message}";
            foreach (var client in clients.OrderByDescending(c => c.Installed))
                list.Children.Add(Card(client));
        }

        private Grid Card(ClientInfo client)
        {
            if (client.Id == "codex") client = client with { Name = "ChatGPT" };
            if (client.Id == "cursor") client = client with { Name = "Grok Build" };
            var card = new Grid { Style = Skin("GlassCard"), CornerRadius = new CornerRadius(18), Padding = new Thickness(16) };
            var panel = new StackPanel { Spacing = 9 };
            card.Children.Add(panel);
            panel.Children.Add(Label($"{client.Name} · {(client.Installed ? "已发现" : "未发现")}", 16));
            if (!string.IsNullOrWhiteSpace(client.Evidence)) panel.Children.Add(Label(client.Evidence, 13));
            if (!string.IsNullOrWhiteSpace(client.Path)) panel.Children.Add(Label(client.Path, 13));
            panel.Children.Add(Label(client.Status, 13));
            if (workspace.Length == 0 || string.IsNullOrWhiteSpace(client.Id)) return card;
            var native = new CheckBox { Content = Label($"同步在职员工的原生角色入口（{owner.company.Employees.Length}）", 14),
                IsChecked = client.Native && client.Automatic && owner.company.Employees.Length > 0 };
            if (client.Native && client.Automatic && owner.company.Employees.Length > 0)
            {
                panel.Children.Add(native);
                panel.Children.Add(new Expander
                {
                    Header = "查看当前在职员工与岗位职责",
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    Content = ReadOnlyText("员工资料", string.Join("\n\n", owner.company.Employees.Select(owner.StaffProfile)))
                });
                native.Click += (_, _) => Invalidate();
            }
            else panel.Children.Add(Label(owner.company.Employees.Length == 0 ? "当前工作区尚无员工。" :
                "可在「手动接入」复制在职员工资料。手动复制的内容不会自动更新。", 13));
            var tools = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            var output = Label(changes.GetValueOrDefault(client.Id, ""), 13);
            var test = Label(checks.GetValueOrDefault(client.Id, ""), 13);
            var review = new StackPanel { Spacing = 8 };

            bool canDisconnect = client.Managed && !string.IsNullOrWhiteSpace(client.DisconnectToken);
            ClientRequest Make(string action) =>
                new(action, workspace, client.Id, project(), writable(), native.IsChecked == true,
                    action == "disconnect" && canDisconnect ? client.DisconnectToken : "");

            async Task Preview(bool disconnect)
            {
                Invalidate();
                int current = revision;
                var initial = Make(disconnect ? "disconnect" : "preview");
                if (disconnect && !canDisconnect) throw new IOException("无法核对断开权限，请重新扫描客户端。");
                output.Text = disconnect ? "请确认要撤销的配置。" : "正在生成预览…";
                ClientRequest approved;
                string summary;
                if (disconnect)
                {
                    approved = initial;
                    summary = "只移除 xopc 管理的接入配置。其他客户端设置保留。";
                }
                else
                {
                    var response = await Core.Read<ClientReply>(initial, null);
                    if (response == null || string.IsNullOrWhiteSpace(response.Token) ||
                        string.IsNullOrWhiteSpace(response.Summary)) throw new IOException("预览不完整，无法确认接入。");
                    approved = initial with { Action = "apply", Token = response.Token };
                    summary = response.Summary;
                }
                if (current != revision || Make(initial.Action) != initial)
                {
                    output.Text = "权限已变更，请重新预览。";
                    return;
                }
                confirmation = review;
                output.Text = "";
                review.Children.Add(Label("本地接入使用下方实际路径，可能影响共用该配置的其他版本。请关闭目标工具后再写入。", 13));
                review.Children.Add(Label($"{client.Name} · 用户级配置\n{client.Path}", 15));
                review.Children.Add(ReadOnlyText("变更预览", summary));
                if (!disconnect)
                    review.Children.Add(Label($"工作区 {workspace}\n记忆范围 · {(initial.Project.Length == 0 ? "整个工作区" : initial.Project)}\n" +
                        $"{(initial.Writable ? "允许在 00-收件箱 新建" : "只读")} · {(initial.Native ? "同步在职员工的原生角色入口，职责和技能通过 MCP 动态读取" : "不同步原生角色入口")}\n" +
                        "客户端可以读取公司、员工、团队与技能资料，并可能把它们和记忆发送至外部模型。对该用户的其他项目也可能生效。", 13));
                var confirm = new Button { Content = disconnect ? "确认断开" : "确认写入用户配置", Style = Skin("PrimaryAction") };
                confirm.Click += async (_, _) => await Guard(output, async () =>
                {
                    if (current != revision || confirmation != review || initial != Make(initial.Action) ||
                        (disconnect && (!canDisconnect || approved.Token != client.DisconnectToken)) ||
                        owner.root == null || Path.GetFullPath(owner.root) != workspace)
                        throw new IOException("工作区或选项已变，请重新预览。");
                    Invalidate();
                    output.Text = "处理中…";
                    var reply = await Core.Read<ClientReply>(approved, null);
                    var result = string.IsNullOrWhiteSpace(reply?.Message) ? "请核对最新配置状态。" : reply.Message;
                    checks.Remove(client.Id);
                    changes[client.Id] = result;
                    output.Text = result;
                    await Scan();
                    progress.Text = $"{client.Name} · {result}\n{progress.Text}";
                });
                review.Children.Add(confirm);
                review.Children.Add(ActionButton("取消", Invalidate));
                review.StartBringIntoView();
            }

            if (client.Automatic && (client.Installed || client.Managed))
            {
                var setup = new Button { Content = client.Managed ? "同步" : "接入", Style = Skin("PrimaryAction") };
                setup.Click += async (_, _) => await Guard(output, () => Preview(false));
                tools.Children.Add(setup);
            }
            else panel.Children.Add(Label("可使用上方手动接入，导入后请在客户端核对。", 13));
            if (client.Installed || client.Managed)
            {
                var check = new Button { Content = "检测连接" };
                ToolTipService.SetToolTip(check, "验证本机 MCP 助手握手，客户端加载情况需另行核实");
                check.Click += async (_, _) => await Guard(test, async () =>
                {
                    Invalidate();
                    checks.Remove(client.Id);
                    test.Text = "正在与本机 MCP 助手握手…";
                    try
                    {
                        var result = await Core.Read<ClientReply>(Make("check"), null);
                        checks[client.Id] = test.Text = string.IsNullOrWhiteSpace(result?.Message)
                            ? "未返回握手结果，请重试。" : result.Message;
                    }
                    catch (Exception ex) { checks[client.Id] = test.Text = "检测失败 · " + ex.Message; }
                });
                tools.Children.Add(check);
            }
            if (client.Managed)
            {
                var disconnect = new Button { Content = "断开", IsEnabled = canDisconnect };
                if (!canDisconnect) panel.Children.Add(Label("无法核对断开权限，请重新扫描客户端。", 13));
                disconnect.Click += async (_, _) => await Guard(output, () => Preview(true));
                tools.Children.Add(disconnect);
            }
            panel.Children.Add(tools);
            panel.Children.Add(output);
            panel.Children.Add(test);
            panel.Children.Add(review);
            return card;
        }
    }
}
