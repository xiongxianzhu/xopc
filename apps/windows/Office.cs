using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;

namespace XOpc;

internal record CompanyData(ulong Version, string Company, Staff[] Templates,
    Staff[] Employees, Team[] Teams, Assignment[] Tasks, string Logo = "",
    string Direction = "", string Goal = "", string Rules = "", Skill[]? Skills = null);
internal record Skill(string Id, string Name, string Prompt);
internal record Staff(string Id, string Name, string Role, string Prompt, string Bio = "", string[]? SkillIds = null, string Model = "");
internal record Team(string Id, string Name, string Lead, string[] Members,
    string Duty = "", string Mode = "lead", string Workflow = "");
internal record Handoff(string Name, string Instructions, string EmployeeId = "", string Result = "", string Model = "");
internal record Assignment(string Id, string Title, string Brief, string TargetType,
    string TargetId, string Instructions, string Status, string Result, string Experience, Handoff[]? Handoffs = null, string[]? ReferenceIds = null,
    string Mode = "parallel", string Lead = "")
{
    public string EffectiveMode => string.IsNullOrEmpty(Mode) ? "parallel" : Mode;
}

public sealed partial class MainWindow
{
    private CompanyData company = null!;
    private string section = "工作台";


    private static TextBlock Label(string text, double size = 15) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, FontSize = size };

    private static TextBox Field(string label, string text = "", bool multi = false) =>
        new() { Header = label, Text = text, AcceptsReturn = multi, BorderThickness = new Thickness(0),
            TextWrapping = multi ? TextWrapping.Wrap : TextWrapping.NoWrap,
            MinHeight = multi ? 116 : 40, MaxHeight = multi ? 240 : 86 };

    private static Button ActionButton(string title, Action action)
    {
        var b = new Button { Content = title };
        b.Click += (_, _) => action();
        return b;
    }

    private void Entry(string title, string description, string verb, Func<Task> action)
    {
        var grid = new Grid { Style = Skin("GlassCard"), Padding = new Thickness(20, 15, 16, 15),
            CornerRadius = new CornerRadius(20), ColumnSpacing = 16 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var line = new StackPanel { Spacing = 4 };
        line.Children.Add(Label(title, 17));
        var subtitle = Label(description, 13);
        subtitle.Style = Skin("Metadata");
        line.Children.Add(subtitle);
        grid.Children.Add(line);
        var glyph = verb switch { "编辑" or "编辑公司" or "公司资料" => EditGlyph, "查看" => ViewGlyph, _ => null };
        var b = glyph == null ? new Button { Content = verb } : ToolButton(verb + " · " + title, glyph);
        b.Click += async (_, _) => await Run(action);
        b.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(b, 1);
        grid.Children.Add(b);
        Items.Children.Add(grid);
    }

    private async void Navigate(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        await Exit(OfficeContent, -10);
        var target = (string)((Button)sender).Tag;
        Message.Text = "";
        if (target == "记忆")
        {
            Office.Visibility = Visibility.Collapsed;
            Workspace.Visibility = Visibility.Visible;
            ShowMemory();
        }
        else Page(target);
    });

    private async void Back(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        if (!await CanLeave()) return;
        await Exit(Detail.Visibility == Visibility.Visible ? Detail : MemoryContent, 15);
        opened = null;
        PaintVisible(Results);
        Body.Text = Location.Text = "";
        Detail.Visibility = Workspace.Visibility = Visibility.Collapsed;
        Hint.Visibility = Office.Visibility = Visibility.Visible;
        Page("工作台");
    });

    private void Page(string target)
    {
        section = target;
        Breadcrumb.Text = target;
        Enter(OfficeContent, 14);
        CompanyLabel.Text = company.Company;
        var hint = company.Company + " · 编辑公司资料";
        ToolTipService.SetToolTip(CompanyName, hint);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(CompanyName, hint);
        HomeBrand.Visibility = target == "工作台" ? Visibility.Visible : Visibility.Collapsed;
        DisplayLogo(RailLogo, company.Company, company.Logo);
        DisplayLogo(HomeLogo, company.Company, company.Logo);
        Heading.Text = target == "工作台" ? company.Company : target;
        DescribeAction(Create, target switch { "技能中心" => "新建技能", "员工" => "新建员工", "团队" => "新建团队", _ => "新建任务" });
        foreach (var button in Navigation.Children.OfType<Button>())
        {
            Mark(button, target);
        }
        Tools.Children.Clear();
        Items.Children.Clear();
        Scroller.ChangeView(null, 0, null);
        switch (target)
        {
            case "技能中心": SkillPage(); break;
            case "员工": StaffPage(); break;
            case "团队":
                if (company.Teams.Length == 0) Items.Children.Add(Label("还没有团队，先从员工中选择成员。"));
                foreach (var t in company.Teams)
                    Entry(t.Name, $"{t.Members.Length} 人    ·    负责人 {Person(t.Lead)}   ·   {ModeFor(t.Mode).Name}\n{t.Duty}".TrimEnd(), "编辑", () => EditTeam(t));
                break;
            case "任务":
                Filters(["全部", "待执行", "待验收", "已验收"], filter =>
                {
                    Items.Children.Clear();
                    foreach (var task in company.Tasks.Reverse().Where(t => filter == "全部" || Status(t) == filter))
                        TaskEntry(task);
                    if (Items.Children.Count == 0) Items.Children.Add(Label("暂无相关任务"));
                });
                break;
            default:
                if (!string.IsNullOrWhiteSpace(company.Direction + company.Goal))
                    Entry(company.Direction.Length > 0 ? company.Direction : "公司目标",
                        company.Goal, "公司资料", EditCompany);
                Items.Children.Add(Label("待验收", 19));
                var pending = company.Tasks.Where(t => t.Status == "submitted").ToList();
                if (pending.Count == 0) Items.Children.Add(Label("暂无待验收任务"));
                foreach (var task in pending) TaskEntry(task);
                Items.Children.Add(Label($"员工   {company.Employees.Length}      团队   {company.Teams.Length}      任务   {company.Tasks.Length}", 18));
                var recent = company.Tasks.Reverse().Where(t => t.Status != "submitted").Take(5).ToList();
                if (recent.Count > 0)
                {
                    Items.Children.Add(Label("最近任务", 19));
                    foreach (var task in recent) TaskEntry(task);
                }
                if (company.Employees.Length == 0)
                    Entry("组建你的公司", "修改公司名称，去员工页聘用内置岗位或创建专属员工。", "编辑公司", EditCompany);
                break;
        }
    }

    private void Filters(string[] names, Action<string> apply)
    {
        var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        Tools.Children.Add(panel);
        void Select(string name)
        {
            foreach (var button in panel.Children.OfType<Button>())
            {
                Mark(button, name);
            }
            apply(name);
        }
        foreach (var name in names) panel.Children.Add(ActionButton(name, () => Select(name)));
        Select(names[0]);
    }

    private enum StaffScope { All, Templates, Employees }
    private StaffScope staffScope;
    private string staffQuery = "";

    private void StaffPage()
    {
        var search = new TextBox { PlaceholderText = "搜索姓名或岗位", Text = staffQuery, CornerRadius = new CornerRadius(20) };
        Tools.Children.Add(SearchBar(search));
        var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        Tools.Children.Add(bar);
        var tabs = new Dictionary<StaffScope, Button>();
        foreach (var scope in Enum.GetValues<StaffScope>())
        {
            var tab = ActionButton("", () => { staffScope = scope; Render(); });
            tab.Tag = scope.ToString();
            tab.MinWidth = 92;
            bar.Children.Add(tab);
            tabs.Add(scope, tab);
        }

        void Render()
        {
            staffQuery = search.Text;
            string term = staffQuery.Trim();
            bool Match(Staff person) => (person.Name + " " + person.Role).Contains(term, StringComparison.OrdinalIgnoreCase);
            var templates = company.Templates.Where(Match).ToArray();
            var employees = company.Employees.Reverse().Where(Match).ToArray();
            int total = templates.Length + employees.Length;
            void Count(StaffScope scope, string label, int count)
            {
                var button = tabs[scope];
                string title = $"{label} {count}";
                button.Content = title;
                Mark(button, staffScope.ToString());
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, title);
            }
            Count(StaffScope.All, "全部", total);
            Count(StaffScope.Templates, "内置", templates.Length);
            Count(StaffScope.Employees, "在职", employees.Length);
            Items.Children.Clear();
            void Section(Staff[] people, bool template)
            {
                string group = template ? "内置模板" : "在职员工";
                Items.Children.Add(Label($"{group} {people.Length}", 18));
                if (people.Length == 0) Items.Children.Add(Label("暂无符合条件的员工", 13));
                foreach (var member in people)
                    Entry(member.Name, member.Role + StaffSummary(member),
                        template ? "聘用" : "编辑", () => EditStaff(member, template));
            }
            if (staffScope != StaffScope.Templates) Section(employees, false);
            if (staffScope != StaffScope.Employees) Section(templates, true);
            Scroller.ChangeView(null, 0, null);
        }
        search.TextChanged += (_, _) => Render();
        Render();
    }

    private string Person(string id) => company.Employees.First(e => e.Id == id).Name;
    private static string Status(Assignment t) =>
        t.Status switch { "submitted" => "待验收", "accepted" => "已验收", _ => "待执行" };
    private string Recipient(Assignment t) => t.TargetType == "employee" ? Person(t.TargetId) :
        company.Teams.First(g => g.Id == t.TargetId).Name;
    private void TaskEntry(Assignment t) =>
        Entry(t.Title, $"{Status(t)}    ·    {Recipient(t)}    ·    {ModeFor(t.EffectiveMode).Name}",
            t.Status == "assigned" ? "执行与交付" : "查看", () => Review(t));

    private async void CreateItem(object sender, RoutedEventArgs args) =>
        await Run(() => section switch { "技能中心" => EditSkill(), "员工" => EditStaff(), "团队" => EditTeam(), _ => Assign() });
    private async void Rename(object sender, RoutedEventArgs args) => await Run(EditCompany);

    // The dialog stays open on a failed write, retaining every input for retry.
    private async Task Form(string title, string verb, UIElement[] fields, Func<Task>? submit,
        Func<bool>? processing = null, Func<bool>? dirty = null)
    {
        var panel = new StackPanel { Spacing = 12 };
        foreach (var element in fields) panel.Children.Add(element);
        var error = Label("");
        error.Style = Skin("AlertLabel");
        panel.Children.Add(error);
        var scroll = new ScrollViewer { Content = panel };
        var dialog = new ContentDialog { XamlRoot = Shell.XamlRoot, RequestedTheme = Shell.RequestedTheme, Style = Skin("DialogGlass"), Title = title,
            Content = scroll, PrimaryButtonText = verb, CloseButtonText = submit == null ? "关闭" : "取消" };
        bool saving = false, discard = false, confirming = false;
        var warning = new StackPanel { Spacing = 12 };
        warning.Children.Add(Label("尚有未提交的草稿，放弃后无法恢复。"));
        void Resume()
        {
            confirming = false;
            dialog.Content = scroll;
            dialog.IsPrimaryButtonEnabled = true;
            dialog.CloseButtonText = "取消";
        }
        warning.Children.Add(ActionButton("继续编辑", Resume));
        warning.Children.Add(ActionButton("放弃草稿", () =>
        {
            discard = true;
            dialog.Hide();
        }));
        dialog.Closing += (_, e) =>
        {
            if (saving || processing?.Invoke() == true) { e.Cancel = true; return; }
            if (discard || e.Result == ContentDialogResult.Primary || dirty?.Invoke() != true) return;
            e.Cancel = true;
            if (confirming) { Resume(); return; }
            confirming = true;
            dialog.Content = warning;
            dialog.IsPrimaryButtonEnabled = false;
            dialog.CloseButtonText = "返回编辑";
        };
        dialog.PrimaryButtonClick += async (_, e) =>
        {
            if (submit == null || saving || processing?.Invoke() == true) { e.Cancel = true; return; }
            var wait = e.GetDeferral();
            saving = true;
            dialog.PrimaryButtonText = "保存中…";
            scroll.IsEnabled = false;
            try { await submit(); }
            catch (Exception ex)
            {
                e.Cancel = true;
                error.Text = "⚠  " + ex.Message;
                error.StartBringIntoView();
            }
            finally
            {
                scroll.IsEnabled = true;
                dialog.PrimaryButtonText = verb;
                saving = false;
                wait.Complete();
            }
        };
        dialog.Closing += async (_, e) =>
        {
            if (e.Cancel || !MotionAllowed || dialog.Content != scroll) return;
            var wait = e.GetDeferral();
            try { await Exit(scroll, 18); }
            finally { wait.Complete(); }
        };
        dialog.Opened += (_, _) => Enter(scroll, 18);
        WatchFocus(dialog);
        activeForm = dialog;
        try { await dialog.ShowAsync(); }
        finally { activeForm = null; }
    }

    private async Task Write(string action, object data)
    {
        var request = JsonSerializer.SerializeToElement(data).EnumerateObject()
            .ToDictionary(p => p.Name, p => (object?)p.Value);
        request["op"] = "opc";
        request["action"] = action;
        request["root"] = root;
        request["version"] = company.Version;
        company = await Core.Call<CompanyData>(request, "state");
        Page(action == "assign" ? "任务" : section);
        Message.Text = "已保存";
    }

    private Task EditStaff(Staff? staff = null, bool template = false)
    {
        var name = Field("姓名", staff?.Name ?? "");
        var role = Field("岗位", staff?.Role ?? "");
        var prompt = Field("职责与提示词", staff?.Prompt ?? "", true);
        var bio = Field("员工简介", staff?.Bio ?? "", true);
        var model = Field("ChatGPT 模型（可选）", staff?.Model ?? "");
        model.PlaceholderText = "沿用 ChatGPT 本地执行器默认配置";
        var skills = new StackPanel { Spacing = 8 };
        var choices = (company.Skills ?? []).Select(skill => new CheckBox
        {
            Tag = skill.Id, Content = Label(skill.Name + "\n" + skill.Prompt, 14),
            IsChecked = staff?.SkillIds?.Contains(skill.Id) == true
        }).ToArray();
        if (choices.Length == 0) skills.Children.Add(Label("先到技能中心新建技能，即可在此绑定。", 13));
        foreach (var choice in choices) skills.Children.Add(choice);
        string[] Selected() => choices.Where(c => c.IsChecked == true).Select(c => (string)c.Tag).ToArray();
        var initial = (name.Text, role.Text, prompt.Text, bio.Text, model.Text);
        var ids = Selected();
        return Form(template ? "聘用员工" : "员工资料", template ? "确认聘用" : "保存",
            [name, role, bio, model, prompt, Label("绑定技能"), skills],
            () => Write("employee", new { id = template ? "" : staff?.Id ?? "", name = name.Text,
                role = role.Text, prompt = prompt.Text, bio = bio.Text, model = model.Text.Trim(), skillIds = Selected() }),
            dirty: () => initial != (name.Text, role.Text, prompt.Text, bio.Text, model.Text) || !ids.SequenceEqual(Selected()));
    }

    private Task EditTeam(Team? team = null)
    {
        if (company.Employees.Length == 0) throw new InvalidOperationException("请先聘用或创建员工");
        var name = Field("团队名称", team?.Name ?? "");
        var order = (team?.Members ?? []).ToList();
        var members = company.Employees.Select(e => new CheckBox
        {
            Content = $"{e.Name} · {e.Role}", Tag = e.Id, IsChecked = team?.Members.Contains(e.Id) ?? false
        }).ToArray();
        var lead = new ComboBox { Header = "负责人（须为成员）", HorizontalAlignment = HorizontalAlignment.Stretch };
        var search = Field("筛选成员");
        var list = new StackPanel();
        var count = Label("");
        void Update()
        {
            var current = (lead.SelectedItem as ComboBoxItem)?.Tag as string ?? team?.Lead;
            lead.Items.Clear();
            foreach (var box in members.Where(m => m.IsChecked == true).OrderBy(m => order.IndexOf((string)m.Tag)))
            {
                var choice = new ComboBoxItem { Content = box.Content, Tag = box.Tag };
                lead.Items.Add(choice);
                if ((string)box.Tag == current) lead.SelectedItem = choice;
            }
            if (lead.SelectedIndex < 0 && lead.Items.Count > 0) lead.SelectedIndex = 0;
            count.Text = $"已选 {order.Count} 人    " + string.Join(" → ", order.Select(Person));
        }
        foreach (var box in members)
        {
            list.Children.Add(box);
            box.Click += (_, _) =>
            {
                var id = (string)box.Tag;
                order.Remove(id);
                if (box.IsChecked == true) order.Add(id);
                Update();
            };
        }
        search.TextChanged += (_, _) =>
        {
            foreach (var box in members)
                box.Visibility = ((string)box.Content).Contains(search.Text.Trim(), StringComparison.OrdinalIgnoreCase)
                    ? Visibility.Visible : Visibility.Collapsed;
        };
        Update();
        var duty = Field("团队职责", team?.Duty ?? "", true);
        var workflow = Field("工作流程与交接要求", team?.Workflow ?? "", true);
        var mode = new ComboBox { Header = "协作模式", HorizontalAlignment = HorizontalAlignment.Stretch };
        var hint = Label("", 13);
        foreach (var option in Modes) mode.Items.Add(new ComboBoxItem { Content = option.Name, Tag = option.Id });
        string CurrentMode() => (mode.SelectedItem as ComboBoxItem)?.Tag as string ?? "lead";
        mode.SelectionChanged += (_, _) => hint.Text = ModeFor(CurrentMode()).Hint;
        mode.SelectedIndex = Array.IndexOf(Modes, ModeFor(team?.Mode));
        string LeadId() => (lead.SelectedItem as ComboBoxItem)?.Tag as string ?? "";
        string[] MemberIds() => order.ToArray();
        var initial = (name.Text, duty.Text, workflow.Text, CurrentMode(), LeadId());
        var initialMembers = MemberIds();
        return Form("团队资料", "保存", [name, mode, hint, lead, search, count,
            new ScrollViewer { Content = list, MaxHeight = 180 }, duty, workflow],
            () => Write("team", new { id = team?.Id ?? "", name = name.Text, lead = LeadId(), members = MemberIds(),
                mode = CurrentMode(), duty = duty.Text, workflow = workflow.Text }),
            dirty: () => initial != (name.Text, duty.Text, workflow.Text, CurrentMode(), LeadId()) ||
                !initialMembers.SequenceEqual(MemberIds()));
    }

    private Task Assign()
    {
        var title = Field("任务名称");
        var brief = Field("共同目标、交付物与验收要求", "", true);
        var target = new ComboBox { Header = "交给", HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var t in company.Teams)
            target.Items.Add(new ComboBoxItem { Content = $"团队 · {t.Name}", Tag = t });
        foreach (var e in company.Employees)
            target.Items.Add(new ComboBoxItem { Content = $"员工 · {e.Name} · {e.Role}", Tag = e });
        if (target.Items.Count == 0) throw new InvalidOperationException("请先聘用或创建员工");
        target.SelectedIndex = 0;
        var references = new StackPanel { Spacing = 10 };
        void Recommend()
        {
            // Changing recipients never carries over approval to send references.
            references.Children.Clear();
            var recipient = (target.SelectedItem as ComboBoxItem)?.Tag;
            if (recipient == null) return;
            var members = recipient is Team team ? team.Members : new[] { ((Staff)recipient).Id };
            string Reason(Assignment previous)
            {
                if (recipient is Team group && previous.TargetType == "team" && previous.TargetId == group.Id)
                    return "推荐 · 同一团队";
                var prior = previous.TargetType == "employee" ? new[] { previous.TargetId } :
                    (previous.Handoffs ?? []).Select(h => h.EmployeeId);
                var matches = members.Intersect(prior).Select(Person).ToArray();
                return matches.Length > 0 ? "推荐 · 同一员工 " + string.Join("、", matches) : "";
            }
            var accepted = company.Tasks.Reverse().Where(t => t.Status == "accepted")
                .Select(t => (Task: t, Reason: Reason(t)))
                .OrderByDescending(item => item.Reason == "推荐 · 同一团队")
                .ThenByDescending(item => item.Reason.Length > 0);
            foreach (var item in accepted)
            {
                var t = item.Task;
                string reason = item.Reason.Length == 0 ? "" : item.Reason + "\n";
                references.Children.Add(new CheckBox { Tag = t.Id, IsChecked = false,
                    Content = Label($"{reason}{t.Title} · {t.Id}\n{t.Experience}", 14) });
            }
            if (references.Children.Count == 0) references.Children.Add(Label("暂无已验收的经验。", 13));
        }
        target.SelectionChanged += (_, _) => Recommend();
        Recommend();
        bool AnyReference() => references.Children.OfType<CheckBox>().Any(box => box.IsChecked == true);
        return Form("新建任务", "派单", [title, target, brief, Label("引用已验收的经验（可选）"),
            Label("仅勾选的经验进入指令。更换执行对象会清空勾选，派单后需另行执行。", 13), references], () =>
        {
            var recipient = ((ComboBoxItem)target.SelectedItem).Tag;
            return Write("assign", new { title = title.Text, brief = brief.Text,
                targetType = recipient is Staff ? "employee" : "team",
                targetId = recipient is Staff e ? e.Id : ((Team)recipient).Id,
                referenceIds = references.Children.OfType<CheckBox>().Where(c => c.IsChecked == true)
                    .Select(c => (string)c.Tag).ToArray() });
        }, dirty: () => title.Text.Length + brief.Text.Length > 0 || target.SelectedIndex != 0 || AnyReference());
    }
}
