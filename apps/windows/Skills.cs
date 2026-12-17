using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.System;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private static readonly (string Id, string Name, string Hint)[] Modes =
    [
        ("lead", "负责人统筹", "负责人先拆解任务，分配工作并汇总验收。"),
        ("sequence", "顺序交接", "按成员顺序交接产物，下一位核对后继续。"),
        ("parallel", "并行分工", "成员分别完成独立事项，负责人合并结果。"),
        ("review", "复核", "执行人与复核人分开，核对证据后交负责人验收。"),
        ("custom", "自定义", "请在工作流程中明确先后顺序、交付物与验收人。")
    ];

    private static (string Id, string Name, string Hint) ModeFor(string? mode)
        => Modes.FirstOrDefault(m => m.Id == mode, Modes[0]);

    private string StaffSummary(Staff staff)
    {
        var names = (company.Skills ?? []).Where(s => staff.SkillIds?.Contains(s.Id) == true)
            .Select(s => s.Name).ToArray();
        return (staff.Bio.Length > 0 ? "\n" + staff.Bio : "") +
            (names.Length > 0 ? "\n技能 · " + string.Join("、", names) : "");
    }

    private sealed record LocalSkill(string Id, string Name, string Description);
    private sealed record SkillCatalog(LocalSkill[] Skills, string Directory, string[]? Imported = null);

    private static async Task<SkillCatalog> ReadSkills(string? path = null)
    {
        object request = path == null ? new { op = "skills", action = "list" }
            : new { op = "skills", action = "import", path };
        var result = await Core.Read<SkillCatalog>(request, null);
        if (result?.Skills == null || !Path.IsPathFullyQualified(result.Directory))
            throw new IOException("本机技能列表不完整，请刷新后重试。");
        return result;
    }

    private static bool MatchesSkill(LocalSkill skill, string query) =>
        skill.Name.Contains(query, StringComparison.OrdinalIgnoreCase) ||
        skill.Description.Contains(query, StringComparison.OrdinalIgnoreCase);

    private static async Task OpenSkillFolder(string directory, string id)
    {
        const string prefix = "local:";
        var name = id.StartsWith(prefix, StringComparison.Ordinal) ? id[prefix.Length..] : "";
        if (!Path.IsPathFullyQualified(directory) || name.Length == 0 || name is "." or ".." ||
            name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)
            throw new IOException("技能目录无效，请刷新列表。");
        var folder = await StorageFolder.GetFolderFromPathAsync(Path.Combine(directory, name));
        if (!await Launcher.LaunchFolderAsync(folder)) throw new IOException("无法打开技能目录。");
    }

    private async Task<string?> PickSkill(bool folder)
    {
        pickingFolder = true;
        try
        {
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            if (folder)
            {
                var picker = new FolderPicker();
                picker.FileTypeFilter.Add("*");
                WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
                return (await picker.PickSingleFolderAsync())?.Path;
            }
            var archive = new FileOpenPicker();
            archive.FileTypeFilter.Add(".zip");
            WinRT.Interop.InitializeWithWindow.Initialize(archive, hwnd);
            return (await archive.PickSingleFileAsync())?.Path;
        }
        finally { pickingFolder = false; }
    }

    private void SkillPage()
    {
        var search = new TextBox { PlaceholderText = "搜索技能名称或描述" };
        Tools.Children.Add(SearchBar(search));
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var status = Label("", 13);
        Tools.Children.Add(StaffChips(actions));
        Tools.Children.Add(Label("仅从可信来源导入包含 SKILL.md 的 ZIP 或文件夹。", 13));
        Tools.Children.Add(status);
        SkillCatalog? catalog = null;
        int revision = 0;
        bool Current(int request) => !closing && request == revision && Tools.Children.Contains(status);

        void Render()
        {
            if (catalog is not { } data || !Current(revision)) return;
            Items.Children.Clear();
            var term = search.Text.Trim();
            foreach (var skill in data.Skills.Where(s => MatchesSkill(s, term)))
                Entry(skill.Name, skill.Description, "打开目录", () => OpenSkillFolder(data.Directory, skill.Id));
            status.Text = $"{Items.Children.Count} / {data.Skills.Length} 个技能 · {data.Directory}";
            if (Items.Children.Count == 0)
                Items.Children.Add(Label(data.Skills.Length == 0 ? "还没有本机技能，请导入 ZIP 或文件夹。" : "没有匹配的技能，请更换关键词。"));
            Scroller.ChangeView(null, 0, null);
        }

        async Task RefreshSkills(string? path = null)
        {
            int request = ++revision;
            status.Text = path == null ? "正在读取本机技能…" : "正在导入技能…";
            try
            {
                var result = await ReadSkills(path);
                if (!Current(request)) return;
                catalog = result;
                Render();
                if (result.Imported is { Length: > 0 } names)
                    ShowToast(names.Length == 1 ? $"已导入 {names[0]}" : $"已导入 {names.Length} 个技能");
            }
            catch (Exception ex)
            {
                if (!Current(request)) return;
                if (path == null)
                {
                    catalog = null;
                    Items.Children.Clear();
                    status.Text = ex.Message;
                }
                else
                {
                    status.Text = "导入失败，请检查技能来源后重试。";
                    Message.Text = ex.Message;
                }
            }
        }

        foreach (bool folder in new[] { false, true })
        {
            var import = new Button { Content = folder ? "导入文件夹" : "导入 ZIP" };
            import.Click += async (_, _) => await Run(async () =>
            {
                if (await PickSkill(folder) is string path) await RefreshSkills(path);
            });
            actions.Children.Add(import);
        }
        var refresh = ToolButton("刷新本机技能", RefreshGlyph);
        refresh.Click += async (_, _) => await Run(() => RefreshSkills());
        actions.Children.Add(refresh);
        search.TextChanged += (_, _) => Render();
        _ = RefreshSkills();
    }

    private async Task<(StackPanel Panel, Func<string[]> Selected, HashSet<string> Available)> SkillBindings(string[] bound)
    {
        var panel = new StackPanel { Spacing = 8 };
        LocalSkill[] local;
        Message.Text = "正在读取本机技能…";
        try { local = (await ReadSkills()).Skills; }
        catch (Exception ex)
        {
            local = [];
            panel.Children.Add(Label($"无法读取本机技能，保留原有绑定。{ex.Message}", 13));
        }
        finally { Message.Text = ""; }

        var byId = local.ToDictionary(s => s.Id);
        var snapshots = (company.Skills ?? []).ToDictionary(s => s.Id);
        var options = bound.Concat(byId.Keys).Distinct().Select(id =>
        {
            if (byId.TryGetValue(id, out var skill)) return skill;
            var name = snapshots.GetValueOrDefault(id)?.Name ?? id;
            return new LocalSkill(id, name, id.StartsWith("local:", StringComparison.Ordinal)
                ? "本机未找到，使用已绑定的工作区快照" : "已绑定的旧版工作区技能");
        }).ToArray();
        var selected = bound.ToHashSet();
        string[] Selected() => options.Where(s => selected.Contains(s.Id)).Select(s => s.Id).ToArray();
        if (options.Length == 0)
            panel.Children.Add(Label("请先到技能中心导入本机技能。", 13));
        else
        {
            var search = new TextBox { PlaceholderText = "搜索技能名称或描述" };
            panel.Children.Add(SearchBar(search));
            var list = new StackPanel { Spacing = 6 };
            panel.Children.Add(list);
            void FilterSkills()
            {
                list.Children.Clear();
                var term = search.Text.Trim();
                foreach (var skill in options.Where(s => MatchesSkill(s, term)))
                {
                    var choice = new CheckBox { Content = Label($"{skill.Name}\n{skill.Description}", 14),
                        IsChecked = selected.Contains(skill.Id) };
                    choice.Click += (_, _) =>
                    {
                        if (choice.IsChecked == true) selected.Add(skill.Id);
                        else selected.Remove(skill.Id);
                    };
                    list.Children.Add(choice);
                }
                if (list.Children.Count == 0) list.Children.Add(Label("没有匹配的技能，请更换关键词。", 13));
            }
            search.TextChanged += (_, _) => FilterSkills();
            FilterSkills();
        }
        return (panel, Selected, byId.Keys.ToHashSet());
    }
}
