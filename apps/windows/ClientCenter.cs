using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed record ClientInfo(string Id = "", string Name = "", bool Installed = false,
        string Evidence = "", string Path = "", bool Automatic = false, bool Native = false,
        string Status = "", bool Managed = false, string DisconnectToken = "", bool AutoDelegate = false, string? DelegationMode = null,
        bool RecordDelegation = false, string Project = "", bool Editable = false);
    private sealed record ClientReply(ClientInfo[]? Clients = null, string Message = "",
        string Token = "", string Summary = "");
    private sealed record ClientRequest(string Action, string Root, string Client = "",
        string Project = "", bool Native = false, string Token = "",
        string RolePrefix = DefaultPrefix, bool Editable = false,
        [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool AutoDelegate = false,
        [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? DelegationMode = null,
        bool RecordDelegation = false)
    {
        public string Op => "clients";
        public bool Writable => false;
    }

    private string StaffProfile(Staff staff)
    {
        var skills = (company.Skills ?? []).Where(s => staff.SkillIds?.Contains(s.Id) == true);
        return $"{staff.Name} · {staff.Role}\n{staff.Bio}\n{staff.Prompt}\n" +
            string.Join("\n", skills.Select(s => $"{s.Name}\n{s.Prompt}"));
    }

    private void AddEmployeeExport(StackPanel manual, ComboBox client)
    {
        if (company.Employees.Length == 0) return;
        var employees = new ComboBox { Header = "员工资料 · 待手动导入", HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var e in company.Employees) employees.Items.Add($"{e.Name} · {e.Role} · {e.Id}");
        var card = ReadOnlyText("角色说明与技能", "");
        var copy = ToolButton("复制员工资料", CopyGlyph);
        var notice = Label("", 13);
        void UpdateProfile()
        {
            card.Text = "";
            copy.IsEnabled = employees.SelectedIndex >= 0 && client.SelectedIndex >= 0;
            if (!copy.IsEnabled) return;
            var staff = company.Employees[employees.SelectedIndex];
            var tool = client.SelectedIndex < ModelTools.Length ? ModelTools[client.SelectedIndex].Id : "";
            card.Text = $"{client.SelectedItem} 模型偏好 · {ModelPreference(staff, tool)}\n" + StaffProfile(staff);
            notice.Text = tool == "workbuddy"
                ? "WorkBuddy 需手动导入员工资料并核对模型。实际模型由客户端决定。"
                : "复制前请检查敏感内容。请在客户端手动导入，并核对模型和权限。";
        }
        employees.SelectionChanged += (_, _) => UpdateProfile();
        client.SelectionChanged += (_, _) => UpdateProfile();
        employees.SelectedIndex = 0;
        copy.Click += (_, _) =>
        {
            try
            {
                var data = new DataPackage();
                data.SetText(card.Text);
                Clipboard.SetContent(data);
                notice.Text = "";
                ShowToast("已复制员工资料，仍需在客户端导入");
            }
            catch (Exception ex) { notice.Text = ex.Message; }
        };
        manual.Children.Add(employees);
        manual.Children.Add(card);
        manual.Children.Add(copy);
        manual.Children.Add(notice);
    }

    private sealed class ClientCenter(MainWindow owner, string workspace, string[] projects)
    {
        private readonly StackPanel list = new() { Spacing = 12 };
        private readonly TextBlock progress = Label("", 13);
        private readonly Button rescan = ToolButton("重新扫描客户端", RefreshGlyph);
        private readonly Dictionary<string, string> checks = new();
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
            var instructions = client.Id switch
            {
                "codex" => "AGENTS.md",
                "claude" => "CLAUDE.md",
                "gemini" => "GEMINI.md",
                _ => null
            };
            var scopes = projects.Prepend("").Append(client.Project ?? "").Distinct(StringComparer.Ordinal).ToArray();
            var scope = new ComboBox { Header = "记忆访问范围", HorizontalAlignment = HorizontalAlignment.Stretch,
                ItemsSource = scopes.Select(p => p.Length == 0 ? "整个工作区" : "项目 · " + p).ToArray(),
                SelectedIndex = Array.IndexOf(scopes, client.Project ?? "") };
            var edit = new ToggleSwitch { Header = "允许整理已有记忆", IsOn = client.Editable };
            string Project() => scope.SelectedIndex < 0 ? client.Project ?? "" : scopes[scope.SelectedIndex];
            if (client.Automatic && (client.Installed || client.Managed))
            {
                var permission = Label(MemoryPermission(Project(), edit.IsOn), 13);
                void Changes()
                {
                    permission.Text = MemoryPermission(Project(), edit.IsOn);
                    Invalidate();
                }
                scope.SelectionChanged += (_, _) => Changes();
                edit.Toggled += (_, _) => Changes();
                panel.Children.Add(scope);
                panel.Children.Add(edit);
                panel.Children.Add(permission);
            }
            var record = new ToggleSwitch { Header = "自动记录委派成果", IsOn = client.RecordDelegation };
            bool SupportsRecording() => (client.Id is "codex" or "claude") && ActiveMode() is "smart" or "preferred" or "full";
            var canSync = client.Native && client.Automatic && owner.company.Employees.Length > 0;
            var native = new CheckBox { Content = Label($"同步在职员工的原生角色入口（{owner.company.Employees.Length}）", 14),
                IsChecked = canSync };
            var mode = client.DelegationMode ?? (client.Managed ? (client.AutoDelegate ? "smart" : "manual") : "preferred");
            string? ActiveMode() => native.IsChecked == true && instructions != null ? mode : null;
            if (canSync)
            {
                panel.Children.Add(native);
                if (instructions != null)
                {
                    var modes = new (string Id, string Title, string Hint)[]
                    {
                        ("manual", "手动委派", "仅在你点名员工或岗位时委派。"),
                        ("smart", "智能委派", "由主会话判断是否需要员工协作。"),
                        ("preferred", "优先委派", "专业任务有匹配岗位时，优先交给员工。"),
                        ("full", "全面委派", "除闲聊和基础问答外，所有执行任务都优先交给员工。")
                    };
                    var title = Label(client.Managed ? $"委派模式 · 已同步{modes.First(m => m.Id == mode).Title}" : "委派模式");
                    var choices = new Grid { ColumnSpacing = 8, RowSpacing = 6 };
                    var hint = Label("", 13);
                    var recordHint = Label("允许该客户端将委派成果写入当前公司的待验收任务。仍需手动验收，不改变记忆权限。", 13);
                    for (int i = 0; i < 2; i++)
                    {
                        choices.ColumnDefinitions.Add(new ColumnDefinition());
                        choices.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                    }
                    void UpdateMode()
                    {
                        record.Visibility = recordHint.Visibility = SupportsRecording() ? Visibility.Visible : Visibility.Collapsed;
                        choices.Visibility = title.Visibility = native.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
                        foreach (Button option in choices.Children)
                        {
                            var selected = (string)option.Tag == mode;
                            option.Style = Skin(selected ? "Chosen" : "Capsule");
                            Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(option, selected ? "已选中" : "");
                        }
                        hint.Text = (native.IsChecked == true ? modes.First(m => m.Id == mode).Hint : "")
                            + (ActiveMode() is null or "manual"
                                ? $"同步后将移除用户级 {instructions} 中已有的 xopc 委派规则，保留其他内容。"
                                : $"同步后，用户级 {instructions} 中的委派规则将影响此客户端的所有项目。");
                    }
                    foreach (var item in modes)
                    {
                        var button = new Button { Content = item.Title, Tag = item.Id, HorizontalAlignment = HorizontalAlignment.Stretch };
                        Grid.SetColumn(button, choices.Children.Count % 2);
                        Grid.SetRow(button, choices.Children.Count / 2);
                        button.Click += (_, _) =>
                        {
                            if (mode == item.Id) return;
                            mode = item.Id;
                            UpdateMode();
                            Invalidate();
                        };
                        choices.Children.Add(button);
                    }
                    panel.Children.Add(title);
                    panel.Children.Add(choices);
                    panel.Children.Add(hint);
                    panel.Children.Add(record);
                    panel.Children.Add(recordHint);
                    record.Toggled += (_, _) => Invalidate();
                    native.Click += (_, _) => UpdateMode();
                    UpdateMode();
                }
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
            if (!canSync && client.AutoDelegate && instructions != null)
                panel.Children.Add(Label($"此前已开启自动委派。同步或断开时将清除用户级 {instructions} 中的 xopc 规则段。", 13));
            var tools = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            var output = Label("", 13);
            var test = Label(checks.GetValueOrDefault(client.Id, ""), 13);
            var review = new StackPanel { Spacing = 8 };

            bool canDisconnect = client.Managed && !string.IsNullOrWhiteSpace(client.DisconnectToken);
            ClientRequest Make(string action) =>
                new(action, workspace, client.Id, action == "check" ? client.Project : Project(), native.IsChecked == true,
                    action == "disconnect" && canDisconnect ? client.DisconnectToken : "",
                    owner.preferences.RolePrefix, action == "check" ? client.Editable : action != "disconnect" && edit.IsOn,
                    action == "preview" && ActiveMode() is "smart" or "preferred" or "full",
                    action == "preview" ? ActiveMode() : null,
                    action == "check" ? client.RecordDelegation : action == "preview" && SupportsRecording() && record.IsOn);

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
                    if (client.AutoDelegate && instructions != null)
                        summary += $"\n用户级 {instructions} 仅清除 xopc 自动委派规则段，保留其他内容。";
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
                if (!disconnect && instructions != null && (canSync || client.AutoDelegate))
                    review.Children.Add(Label(initial.AutoDelegate
                        ? $"自动委派已选中，将写入用户级 {instructions}，可能影响其他项目。"
                        : client.AutoDelegate ? $"将关闭自动委派，仅清除用户级 {instructions} 中的 xopc 规则段。" : "自动委派关闭。", 13));
                if (!disconnect)
                    review.Children.Add(Label($"工作区 {workspace}\n记忆范围 · {(initial.Project.Length == 0 ? "整个工作区" : initial.Project)}\n" +
                        $"{MemoryPermission(initial.Project, initial.Editable)}\n" +
                        $"{(initial.Native ? "同步在职员工的原生角色入口，职责和技能通过 MCP 动态读取" : "不同步原生角色入口")}\n" +
                        "MCP 权限授予整个客户端，可能影响其他项目。客户端可读取公司、员工、团队与技能资料，并可能把它们和记忆发送至外部模型。", 13));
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
                    checks.Remove(client.Id);
                    output.Text = "";
                    if (string.IsNullOrWhiteSpace(reply?.Message))
                    {
                        output.Text = "未返回操作结果，请核对最新配置状态。";
                        return;
                    }
                    owner.ShowToast($"{client.Name} · {reply.Message}");
                    try { await Scan(); }
                    catch (Exception ex) { progress.Text = "刷新客户端列表失败。" + ex.Message; }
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
