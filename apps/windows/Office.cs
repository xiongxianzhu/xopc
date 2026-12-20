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
    string Direction = "", string Goal = "", string Rules = "", Skill[]? Skills = null,
    Dictionary<string, string>? DismissedEmployees = null);
internal record Skill(string Id, string Name, string Prompt);
internal record Staff(string Id, string Name, string Role, string Prompt, string Bio = "", string[]? SkillIds = null,
    string AgentName = "", bool UsePrefix = true, string Category = "general",
    string Model = "", Dictionary<string, string>? ToolModels = null, string Avatar = "");
internal record Team(string Id, string Name, string Lead, string[] Members,
    string Duty = "", string Mode = "lead", string Workflow = "");
internal record Handoff(string Name, string Instructions, string EmployeeId = "", string Result = "", string Model = "");
internal record Assignment(string Id, string Title, string Brief, string TargetType,
    string TargetId, string Instructions, string Status, string Result, string Experience, Handoff[]? Handoffs = null, string[]? ReferenceIds = null,
    string Mode = "parallel", string Lead = "", string? ExperiencePath = null, string? DeliverySource = null)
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

    private void Entry(string title, string description, string verb, Func<Task> action, Button? secondary = null, string? avatar = null)
    {
        var grid = new Grid { Style = Skin("GlassCard"), Padding = new Thickness(20, 15, 16, 15),
            CornerRadius = new CornerRadius(20), ColumnSpacing = 16 };
        if (avatar != null)
        {
            var portrait = new Grid { Width = 40, Height = 40, Style = Skin("Sheet"), VerticalAlignment = VerticalAlignment.Center };
            DisplayLogo(portrait, title, avatar);
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.Children.Add(portrait);
        }
        var line = new StackPanel { Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(line, grid.ColumnDefinitions.Count);
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.Children.Add(Label(title, 17));
        var subtitle = Label(description, 13);
        subtitle.Style = Skin("Metadata");
        line.Children.Add(subtitle);
        grid.Children.Add(line);
        var glyph = verb switch { "编辑" or "编辑公司" or "公司资料" => EditGlyph, "查看" => ViewGlyph, _ => null };
        var b = glyph == null ? new Button { Content = verb } : ToolButton(verb + " · " + title, glyph);
        if (secondary != null)
        {
            grid.ColumnSpacing = 8;
            secondary.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(secondary, grid.ColumnDefinitions.Count);
            grid.Children.Add(secondary);
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            DescribeAction(b, verb + " · " + title);
        }
        b.Click += async (_, _) =>
        {
            // Refresh can move another template under the pointer between clicks.
            if (verb == "聘用" && Environment.TickCount64 < nextHire) return;
            await Run(action);
        };
        b.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(b, grid.ColumnDefinitions.Count);
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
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

    private bool checkingTasks;
    private (string Path, DateTime Modified, long Size)? companyStamp;

    private async void RefreshTasksIfChanged()
    {
        if (root == null || section is not ("任务" or "工作台") || Office.Visibility != Visibility.Visible ||
            checkingTasks || busy || closing || activeForm != null || backgrounded) return;
        var path = System.IO.Path.Combine(root, ".xopc", "company.json");
        var before = company;
        long epoch = workspaceEpoch;
        checkingTasks = true;
        try
        {
            var file = new System.IO.FileInfo(path);
            if (!file.Exists) return;
            var stamp = (path, file.LastWriteTimeUtc, file.Length);
            if (companyStamp == stamp) return;
            var next = await Core.Call<CompanyData>(new { op = "opc", root, action = "load", version = 0 }, "state");
            file.Refresh();
            if (busy || closing || activeForm != null || epoch != workspaceEpoch || !ReferenceEquals(before, company) ||
                Office.Visibility != Visibility.Visible || section is not ("任务" or "工作台") ||
                !file.Exists || stamp != (path, file.LastWriteTimeUtc, file.Length)) return;
            companyStamp = stamp;
            if (next.Version == before.Version) return;
            company = next;
            Page(section, refreshing: true);
        }
        catch (Exception ex) { Message.Text = "刷新任务失败。" + ex.Message; }
        finally { checkingTasks = false; }
    }

    private void Page(string target, bool refreshing = false)
    {
        section = target;
        Breadcrumb.Text = target;
        if (!refreshing) Enter(OfficeContent, 14);
        CompanyLabel.Text = company.Company;
        var hint = company.Company + " · 编辑公司资料";
        ToolTipService.SetToolTip(CompanyName, hint);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(CompanyName, hint);
        HomeBrand.Visibility = target == "工作台" ? Visibility.Visible : Visibility.Collapsed;
        DisplayLogo(RailLogo, company.Company, company.Logo);
        DisplayLogo(HomeLogo, company.Company, company.Logo);
        Heading.Text = target == "工作台" ? company.Company : target;
        Create.Visibility = target == "技能中心" ? Visibility.Collapsed : Visibility.Visible;
        DescribeAction(Create, target switch { "员工" => "新建员工", "团队" => "新建团队", _ => "新建任务" });
        foreach (var button in Navigation.Children.OfType<Button>())
        {
            Mark(button, target);
        }
        Tools.Children.Clear();
        Items.Children.Clear();
        if (!refreshing) Scroller.ChangeView(null, 0, null);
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
                var taskSearch = new TextBox { PlaceholderText = "搜索任务标题或说明" };
                var taskFilter = "全部";
                Tools.Children.Add(SearchBar(taskSearch));
                var taskFilters = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                Tools.Children.Add(StaffChips(taskFilters));
                var taskButtons = new Dictionary<string, Button>();

                void RenderTasks()
                {
                    var term = taskSearch.Text.Trim();
                    bool Matches(Assignment task) => term.Length == 0 ||
                        (task.Title + " " + task.Brief).Contains(term, StringComparison.OrdinalIgnoreCase);
                    var visible = company.Tasks.Reverse()
                        .Where(task => (taskFilter == "全部" || Status(task) == taskFilter) && Matches(task))
                        .ToArray();

                    foreach (var item in taskButtons)
                    {
                        var count = item.Key == "全部" ? company.Tasks.Length : company.Tasks.Count(task => Status(task) == item.Key);
                        item.Value.Content = $"{item.Key} {count}";
                        Mark(item.Value, taskFilter);
                    }

                    Items.Children.Clear();
                    foreach (var task in visible) TaskEntry(task);
                    if (visible.Length > 0) return;

                    Items.Children.Add(Label(company.Tasks.Length == 0
                        ? "暂无任务。派单后或客户端开启「自动记录委派成果」并提交成果后，任务会显示在这里。"
                        : term.Length > 0
                            ? "没有匹配的任务。"
                            : "当前筛选没有任务。可查看全部任务。", 14));
                    if (company.Tasks.Length > 0)
                    {
                        var reset = ActionButton("查看全部任务", () =>
                        {
                            taskFilter = "全部";
                            taskSearch.Text = "";
                            RenderTasks();
                        });
                        reset.Style = Skin("Capsule");
                        Items.Children.Add(reset);
                    }
                }

                foreach (var name in new[] { "全部", "待执行", "待验收", "已验收" })
                {
                    var button = ActionButton(name, () =>
                    {
                        taskFilter = name;
                        RenderTasks();
                    });
                    button.Tag = name;
                    taskButtons.Add(name, button);
                    taskFilters.Children.Add(button);
                }
                taskSearch.TextChanged += (_, _) => RenderTasks();
                RenderTasks();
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
    private static readonly (string Id, string Name)[] StaffCategories =
        [("xdev", "软件研发"), ("xdrama", "AI 漫剧"), ("general", "公司通用")];
    private StaffScope staffScope;
    private string staffCategory = "";
    private string staffQuery = "";
    private long nextHire;
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDoubleClickTime();

    private static ScrollViewer StaffChips(StackPanel bar) => new()
    {
        Content = bar, HorizontalScrollMode = ScrollMode.Enabled,
        HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollMode = ScrollMode.Disabled,
        VerticalScrollBarVisibility = ScrollBarVisibility.Disabled
    };

    private void StaffPage()
    {
        Tools.Children.Add(Label("员工是按岗位分工的子智能体（Sub Agent），可独立执行任务或加入团队。", 14));
        var search = new TextBox { PlaceholderText = "搜索姓名或岗位", Text = staffQuery, CornerRadius = new CornerRadius(20) };
        Tools.Children.Add(SearchBar(search));
        var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        Tools.Children.Add(StaffChips(bar));
        var tabs = new Dictionary<StaffScope, Button>();
        var categories = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var categoryRow = new Grid { ColumnSpacing = 10 };
        categoryRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        categoryRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        categoryRow.Children.Add(StaffChips(categories));
        var hire = new Button { Style = Skin("PrimaryAction"), VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(hire, 1);
        categoryRow.Children.Add(hire);
        Tools.Children.Add(categoryRow);
        string[] templateIds = [];
        hire.Click += async (_, _) =>
        {
            if (templateIds.Length == 0 || busy) return;
            await Run(() => Write("hireTemplates", new { templateIds }));
        };
        var categoryTabs = new Dictionary<string, Button>();
        var filters = StaffCategories.Prepend((Id: "", Name: "全部分类")).ToArray();
        foreach (var scope in Enum.GetValues<StaffScope>())
        {
            var tab = ActionButton("", () => { staffScope = scope; Render(); });
            tab.Tag = scope.ToString();
            tab.MinWidth = 92;
            bar.Children.Add(tab);
            tabs.Add(scope, tab);
        }
        foreach (var category in filters)
        {
            var tab = ActionButton("", () => { staffCategory = category.Id; Render(); });
            tab.Tag = category.Id;
            tab.Padding = new Thickness(12, 8, 12, 8);
            categories.Children.Add(tab);
            categoryTabs.Add(category.Id, tab);
        }

        void Render()
        {
            staffQuery = search.Text;
            string term = staffQuery.Trim();
            bool Match(Staff person) => (person.Name + " " + person.Role).Contains(term, StringComparison.OrdinalIgnoreCase);
            var matchingTemplates = company.Templates.Where(Match).ToArray();
            var matchingEmployees = company.Employees.Reverse().Where(Match).ToArray();
            bool InCategory(Staff person) => staffCategory.Length == 0 || person.Category == staffCategory;
            var templates = matchingTemplates.Where(InCategory).ToArray();
            var employees = matchingEmployees.Where(InCategory).ToArray();
            // A hire is scoped by category and search, even on the in-service tab.
            var staffed = company.Employees.Select(e => e.Role.Trim()).ToHashSet(StringComparer.Ordinal);
            templateIds = templates.Where(t => staffed.Add(t.Role.Trim())).Select(t => t.Id).ToArray();
            hire.IsEnabled = templateIds.Length > 0;
            hire.Content = hire.IsEnabled ? $"一键聘用 {templateIds.Length} 人" :
                templates.Length == 0 ? "无匹配模板" : "已全部聘用";
            DescribeAction(hire, hire.IsEnabled
                ? $"一键聘用 {templateIds.Length} 人，按分类和搜索结果补齐尚未在职的岗位"
                : (string)hire.Content);
            int total = templates.Length + employees.Length;
            static void Count(Button button, string selected, string label, int count)
            {
                string title = $"{label} {count}";
                button.Content = title;
                Mark(button, selected);
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, title);
            }
            Count(tabs[StaffScope.All], staffScope.ToString(), "全部", total);
            Count(tabs[StaffScope.Templates], staffScope.ToString(), "内置", templates.Length);
            Count(tabs[StaffScope.Employees], staffScope.ToString(), "在职", employees.Length);
            foreach (var category in filters)
            {
                bool Included(Staff person) => category.Id.Length == 0 || person.Category == category.Id;
                int count = (staffScope == StaffScope.Employees ? 0 : matchingTemplates.Count(Included))
                    + (staffScope == StaffScope.Templates ? 0 : matchingEmployees.Count(Included));
                Count(categoryTabs[category.Id], staffCategory, category.Name, count);
            }
            Items.Children.Clear();
            void Section(Staff[] people, bool template)
            {
                string group = template ? "内置模板" : "在职员工";
                Items.Children.Add(Label($"{group} {people.Length}", 18));
                if (people.Length == 0) Items.Children.Add(Label("暂无符合条件的员工", 13));
                foreach (var member in people)
                {
                    var edit = ToolButton((template ? "编辑后聘用" : "编辑") + " · " + member.Name, EditGlyph);
                    edit.Click += async (_, _) => await Run(() => EditStaff(member, template));
                    var category = StaffCategories.First(c => c.Id == member.Category).Name;
                    var subtitle = member.Name == member.Role ? category : $"{member.Role}   ·   {category}";
                    Entry(member.Name, subtitle + StaffSummary(member), template ? "聘用" : "解雇",
                        () => template ? Hire(member) : ConfirmDismiss(member), edit, member.Avatar);
                }
            }
            if (staffScope != StaffScope.Templates) Section(employees, false);
            if (staffScope != StaffScope.Employees) Section(templates, true);
            Scroller.ChangeView(null, 0, null);
        }
        search.TextChanged += (_, _) => Render();
        Render();
    }

    private async Task Hire(Staff template)
    {
        await Write("employee", new { id = "", name = template.Name, role = template.Role,
            category = template.Category, avatar = template.Avatar, model = template.Model, toolModels = template.ToolModels ?? new Dictionary<string, string>(),
            prompt = template.Prompt, bio = template.Bio,
            agentName = template.AgentName, usePrefix = template.UsePrefix, skillIds = template.SkillIds ?? [], localSkillIds = Array.Empty<string>() }, $"已聘用 {template.Name}");
        nextHire = Environment.TickCount64 + GetDoubleClickTime();
    }

    private Task ConfirmDismiss(Staff member) =>
        Form("确认解雇员工？", "确认解雇",
            [Label($"{member.Name}（{member.Role}）"), Label("解雇后将从在职列表移除，已提交和已验收的任务会保留。", 14)],
            async () =>
            {
                await Write("dismiss", new { id = member.Id }, $"已解雇 {member.Name}");
            });

    private string Person(string id) => Person(id, null);

    private string Person(string id, Handoff[]? handoffs)
    {
        var current = company.Employees.FirstOrDefault(e => e.Id == id);
        if (current != null) return current.Name;
        var name = handoffs?.FirstOrDefault(h => h.EmployeeId == id)?.Name
            ?? company.DismissedEmployees?.GetValueOrDefault(id);
        return string.IsNullOrWhiteSpace(name) ? "已离职员工" : $"{name}（已离职）";
    }
    private static string Status(Assignment t) =>
        t.Status switch { "submitted" => "待验收", "accepted" => "已验收", _ => "待执行" };
    private string Recipient(Assignment t) => t.DeliverySource != null
        ? t.DeliverySource + " · " + string.Join("、", (t.Handoffs ?? []).Select(h => h.Name))
        : t.TargetType == "employee" ? Person(t.TargetId, t.Handoffs) :
        company.Teams.First(g => g.Id == t.TargetId).Name;
    private void TaskEntry(Assignment t) =>
        Entry(t.Title, $"{Status(t)}    ·    {Recipient(t)}    ·    {ModeFor(t.EffectiveMode).Name}",
            t.Status == "assigned" ? "执行与交付" : "查看", () => Review(t));

    private async void CreateItem(object sender, RoutedEventArgs args) =>
        await Run(() => section switch { "技能中心" => Task.CompletedTask, "员工" => EditStaff(), "团队" => EditTeam(), _ => Assign() });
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
        var overlay = new Canvas { IsHitTestVisible = false };
        overlay.SizeChanged += ResizeToasts;
        var content = new Grid();
        content.Children.Add(scroll);
        content.Children.Add(overlay);
        var dialog = new ContentDialog { XamlRoot = Shell.XamlRoot, RequestedTheme = Shell.RequestedTheme, Style = Skin("DialogGlass"), Title = title,
            Content = content, PrimaryButtonText = verb, CloseButtonText = submit == null ? "关闭" : "取消" };
        bool saving = false, discard = false, confirming = false;
        var warning = new StackPanel { Spacing = 12 };
        warning.Children.Add(Label("尚有未提交的草稿，放弃后无法恢复。"));
        void Resume()
        {
            confirming = false;
            dialog.Content = content;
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
            if (e.Cancel || !MotionAllowed || dialog.Content != content) return;
            var wait = e.GetDeferral();
            try { await Exit(scroll, 18); }
            finally { wait.Complete(); }
        };
        dialog.Opened += (_, _) => Enter(scroll, 18);
        WatchFocus(dialog);
        activeForm = dialog;
        dialogToasts = overlay;
        try { await dialog.ShowAsync(); }
        finally
        {
            activeForm = null;
            dialogToasts = null;
            if (toast?.Parent == overlay) AttachToast(WindowToasts);
        }
    }

    private async Task Write(string action, object data, string? success = null, Team? baselineTeam = null)
    {
        var request = JsonSerializer.SerializeToElement(data).EnumerateObject()
            .ToDictionary(p => p.Name, p => (object?)p.Value);
        if (baselineTeam != null) request["baselineTeam"] = baselineTeam;
        request["op"] = "opc";
        request["action"] = action;
        request["root"] = root;
        request["version"] = company.Version;
        int previousCount = company.Employees.Length;
        company = await Core.Call<CompanyData>(request, "state");
        Page(action == "assign" ? "任务" : section);
        ShowToast(success ?? (action switch
        {
            "assign" => "已派发任务",
            "hireTemplates" => $"已聘用 {company.Employees.Length - previousCount} 人",
            "submit" => "已提交任务结果",
            "accept" => company.Tasks.FirstOrDefault(t => t.Id == request["id"]?.ToString()) is Assignment saved
                ? "已写入 " + ExperienceFile(saved) : "已验收并写入记忆",
            "deliver" => "已保存个人成果，整单尚未提交",
            _ => "已保存"
        }));
    }

    private async Task EditStaff(Staff? staff = null, bool template = false)
    {
        var name = Field("姓名", staff?.Name ?? "");
        var avatar = ImagePicker(name, staff?.Avatar ?? "", "头像");
        var role = Field("岗位", staff?.Role ?? "");
        var category = staff?.Category ?? (staffCategory.Length == 0 ? "general" : staffCategory);
        var categoryBar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        void UpdateCategory()
        {
            foreach (var button in categoryBar.Children.OfType<Button>()) Mark(button, category);
        }
        foreach (var item in StaffCategories)
        {
            var choice = ActionButton(item.Name, () => { category = item.Id; UpdateCategory(); });
            choice.Tag = item.Id;
            categoryBar.Children.Add(choice);
        }
        UpdateCategory();
        var agent = Field("Agent 名称", staff?.AgentName ?? "");
        agent.PlaceholderText = "留空按岗位自动生成";
        var prefix = preferences.RolePrefix + "-";
        var usePrefix = new ToggleSwitch { Header = $"使用前缀（{prefix}）", IsOn = staff?.UsePrefix ?? true };
        var preview = Label("", 13);
        const string invalidName = "Agent 名称可留空，或输入 1–40 位小写字母或数字，组间可用单个连字符。";
        bool ValidName() => agent.Text.Length == 0 || ValidAgentPart(agent.Text, 40);
        void PreviewName()
        {
            if (!ValidName()) preview.Text = invalidName;
            else if (agent.Text.Length == 0) preview.Text = "留空按岗位自动命名，最终名称请查看接入预览。";
            else preview.Text = $"同步后　{(usePrefix.IsOn ? prefix : "")}{agent.Text}";
        }
        agent.TextChanged += (_, _) => PreviewName();
        usePrefix.Toggled += (_, _) => PreviewName();
        PreviewName();
        var prompt = Field("职责与提示词", staff?.Prompt ?? "", true);
        var bio = Field("员工简介", staff?.Bio ?? "", true);
        var models = new EmployeeModels(staff);
        var (skills, selected, available) = await SkillBindings(staff?.SkillIds ?? []);
        var initial = (name.Text, role.Text, category, prompt.Text, bio.Text, agent.Text, usePrefix.IsOn);
        var ids = selected();
        await Form(template ? "聘用员工" : "员工资料", template ? "确认聘用" : "保存",
            [avatar.Panel, name, role, Label("员工分类"), StaffChips(categoryBar), agent, usePrefix, preview, models.Panel, bio, prompt, Label("绑定技能"), skills],
            () =>
            {
                if (!ValidName()) throw new ArgumentException(invalidName);
                var skillIds = selected();
                return Write("employee", new { id = template ? "" : staff?.Id ?? "", name = name.Text,
                    agentName = agent.Text, usePrefix = usePrefix.IsOn, role = role.Text, category, prompt = prompt.Text,
                    avatar = avatar.Value(), model = models.Default, toolModels = models.Validated(),
                    bio = bio.Text, skillIds, localSkillIds = skillIds.Where(available.Contains).ToArray() },
                    template ? $"已聘用 {name.Text}" : "已保存员工资料");
            },
            processing: avatar.Picking,
            dirty: () => avatar.Value() != (staff?.Avatar ?? "") || initial != (name.Text, role.Text, category, prompt.Text, bio.Text, agent.Text, usePrefix.IsOn)
                || models.Changed || !ids.SequenceEqual(selected()));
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
        var baselineTeam = team == null ? null : team with { Members = initialMembers };
        return Form("团队资料", "保存", [name, mode, hint, lead, search, count,
            new ScrollViewer { Content = list, MaxHeight = 180 }, duty, workflow],
            () => Write("team", new { id = team?.Id ?? "", name = name.Text, lead = LeadId(), members = MemberIds(),
                mode = CurrentMode(), duty = duty.Text, workflow = workflow.Text }, baselineTeam: baselineTeam),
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
        var memoryPaths = new List<string>();
        var memories = MemoryReferences(memoryPaths);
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
        target.SelectionChanged += (_, _) =>
        {
            memoryPaths.Clear();
            memories.IsExpanded = false;
            memories.Header = "引用 Markdown 记忆 · 已选 0";
            Recommend();
        };
        Recommend();
        bool AnyReference() => references.Children.OfType<CheckBox>().Any(box => box.IsChecked == true);
        return Form("新建任务", "派单", [title, target, brief, Label("引用已验收的经验（可选）"),
            Label("仅勾选的经验进入指令。更换执行对象会清空勾选，派单后需另行执行。", 13), memories, references], () =>
        {
            var recipient = ((ComboBoxItem)target.SelectedItem).Tag;
            return Write("assign", new { title = title.Text, brief = brief.Text,
                targetType = recipient is Staff ? "employee" : "team",
                targetId = recipient is Staff e ? e.Id : ((Team)recipient).Id,
                memoryPaths = memoryPaths.ToArray(),
                referenceIds = references.Children.OfType<CheckBox>().Where(c => c.IsChecked == true)
                    .Select(c => (string)c.Tag).ToArray() });
        }, dirty: () => title.Text.Length + brief.Text.Length > 0 || target.SelectedIndex != 0 || memoryPaths.Count > 0 || AnyReference());
    }
}
