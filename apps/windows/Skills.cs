using System;
using System.Linq;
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
        return (!string.IsNullOrWhiteSpace(staff.Model) ? "   ·   " + staff.Model : "") +
            (staff.Bio.Length > 0 ? "\n" + staff.Bio : "") +
            (names.Length > 0 ? "\n技能 · " + string.Join("、", names) : "");
    }

    private void SkillPage()
    {
        var search = new TextBox { PlaceholderText = "搜索技能名称", CornerRadius = new CornerRadius(20) };
        Tools.Children.Add(SearchBar(search));
        Tools.Children.Add(Label("技能是可复用的本地指令。可在员工资料中绑定，不会安装插件或授予工具权限。", 13));
        void List()
        {
            Items.Children.Clear();
            foreach (var skill in (company.Skills ?? []).Reverse()
                .Where(s => s.Name.Contains(search.Text.Trim(), StringComparison.OrdinalIgnoreCase)))
            {
                int uses = company.Employees.Count(e => e.SkillIds?.Contains(skill.Id) == true);
                Entry(skill.Name, $"已绑定 {uses} 名员工\n{skill.Prompt}", "编辑", () => EditSkill(skill));
            }
            if (Items.Children.Count == 0) Items.Children.Add(Label("没有符合条件的技能，可新建一条指令。"));
        }
        search.TextChanged += (_, _) => List();
        List();
    }

    private Task EditSkill(Skill? skill = null)
    {
        var name = Field("技能名称", skill?.Name ?? "");
        var prompt = Field("用途与指令", skill?.Prompt ?? "", true);
        var initial = (name.Text, prompt.Text);
        return Form(skill == null ? "新建技能" : "编辑技能", "保存", [name, prompt],
            () => Write("skill", new { id = skill?.Id ?? "", name = name.Text, prompt = prompt.Text }),
            dirty: () => initial != (name.Text, prompt.Text));
    }
}
