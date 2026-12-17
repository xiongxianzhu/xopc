using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private static string ExperienceFile(Assignment task) =>
        string.IsNullOrWhiteSpace(task.ExperiencePath) ? $"20-项目/xopc/经验/{task.Id}.md" : task.ExperiencePath;

    private Expander MemoryReferences(List<string> selected)
    {
        var assigned = company.Tasks.Where(t => t.Status == "accepted").Select(ExperienceFile).ToHashSet();
        var candidates = notes.Where(n => n.Path.EndsWith(".md", StringComparison.OrdinalIgnoreCase) &&
                !assigned.Contains(n.Path))
            .Select(n =>
            {
                var filename = Path.GetFileNameWithoutExtension(n.Path);
                var first = n.Content[..Math.Min(150, n.Content.Length)].Split('\r', '\n')[0];
                var title = first.StartsWith("# ", StringComparison.Ordinal) ? first[2..].Trim() : filename;
                return (n.Path, filename, title, preview: new Row(n, "").Preview);
            }).ToArray();
        var search = new TextBox { PlaceholderText = "搜索记忆标题或文件名" };
        var panel = new StackPanel { Spacing = 8 };
        panel.Children.Add(Label("可选其他设备同步的 Markdown 笔记。所选正文会写入任务指令，执行时可能发送至外部模型。请核对敏感内容。", 13));
        panel.Children.Add(SearchBar(search));
        var selection = Label("", 13);
        panel.Children.Add(selection);
        var list = new StackPanel { Spacing = 8 };
        var scroll = new ScrollViewer { Content = list, MaxHeight = 250 };
        panel.Children.Add(scroll);
        var picker = new Expander { Content = panel, HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch, BorderThickness = new Thickness(0) };
        void Update()
        {
            picker.Header = $"引用 Markdown 记忆 · 已选 {selected.Count}";
            selection.Text = string.Join("\n", selected);
        }
        void Render(int limit)
        {
            var term = search.Text.Trim();
            list.Children.Clear();
            foreach (var row in candidates.Where(n => n.filename.Contains(term, StringComparison.OrdinalIgnoreCase) ||
                n.title.Contains(term, StringComparison.OrdinalIgnoreCase)).Take(limit + 1))
            {
                if (list.Children.Count == limit)
                {
                    list.Children.Add(ActionButton("显示更多", () => Render(limit + 40)));
                    break;
                }
                var box = new CheckBox { Content = Label($"{row.title}\n{row.Path}\n{row.preview}", 13),
                    IsChecked = selected.Contains(row.Path) };
                box.Click += (_, _) =>
                {
                    if (box.IsChecked == true) selected.Add(row.Path);
                    else selected.Remove(row.Path);
                    Update();
                };
                list.Children.Add(box);
            }
            if (list.Children.Count == 0) list.Children.Add(Label("没有匹配的记忆。", 13));
        }
        Update();
        search.TextChanged += (_, _) => { Render(40); scroll.ChangeView(null, 0, null); };
        picker.Expanding += (_, _) => { Update(); Render(40); };
        return picker;
    }
}
