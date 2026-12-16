using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed class Delivery(Handoff handoff, TextBox editor, Expander card)
    {
        internal Handoff Handoff { get; } = handoff;
        internal TextBox Editor { get; } = editor;
        internal Expander Card { get; } = card;
        internal string Saved { get; set; } = editor.Text;
        internal bool Changed => Editor.Text != Saved;
    }

    private static TextBox ReadOnlyText(string title, string content)
    {
        var text = Field(title, content, true);
        text.IsReadOnly = true;
        return text;
    }

    private static Button CopyInstruction(string label, string instruction, TextBlock feedback)
    {
        var copy = ToolButton(label, CopyGlyph);
        copy.Click += (_, _) =>
        {
            try
            {
                var data = new DataPackage();
                data.SetText(instruction);
                Clipboard.SetContent(data);
                feedback.Text = "已复制指令，可粘贴到主会话执行。";
            }
            catch (Exception ex) { feedback.Text = ex.Message; }
        };
        return copy;
    }

    private async Task Review(Assignment task)
    {
        bool pending = false;
        var deliveries = new List<Delivery>();
        Scheduler? execution = null;
        bool Locked() => pending || execution?.Locked == true;
        var fields = new List<UIElement>
        {
            Label($"{Recipient(task)}   ·   {Status(task)}"), Label(task.Brief)
        };
        if (task.ReferenceIds is { Length: > 0 })
            fields.Add(Label("引用经验 · " + string.Join("、", task.ReferenceIds), 13));

        // One explicit consent per dispatch. Only the exact, read-only snapshot is sent.
        StackPanel Dispatch(string instructions, string model, TextBox editor)
        {
            var panel = new StackPanel { Spacing = 8 };
            var feedback = Label("", 13);
            var scope = $"当前岗位（{ModelName(model)}）";
            var confirm = new CheckBox { Content = Label(
                $"我已核对{scope}指令、技能与引用内容，同意向 ChatGPT 发送该指令。可能消耗额度，只读环境仍可能读取本机资料。", 13) };
            var send = new Button { Content = "仅执行本岗位", IsEnabled = false };
            void Update() => send.IsEnabled = confirm.IsChecked == true && editor.Text.Length == 0;
            confirm.Click += (_, _) => Update();
            editor.TextChanged += (_, _) => Update();
            send.Click += async (_, _) =>
            {
                if (Locked() || confirm.IsChecked != true || editor.Text.Length > 0) return;
                pending = true;
                confirm.IsEnabled = send.IsEnabled = false;
                editor.IsReadOnly = true;
                feedback.Text = "正在等待 ChatGPT 返回…";
                try
                {
                    var request = new { op = "dispatch", instructions, single = true, model };
                    editor.Text = await Core.Call<string>(request, "result");
                    feedback.Text = "已填入草稿，请核对后保存或提交。";
                    editor.StartBringIntoView();
                }
                catch (Exception ex) { feedback.Text = ex.Message; }
                finally
                {
                    pending = false;
                    confirm.IsEnabled = true;
                    editor.IsReadOnly = false;
                    confirm.IsChecked = false;
                    Update();
                }
            };
            panel.Children.Add(confirm);
            panel.Children.Add(send);
            panel.Children.Add(feedback);
            return panel;
        }

        var fullFeedback = Label("", 13);
        fields.Add(ReadOnlyText("整单指令", task.Instructions));
        fields.Add(CopyInstruction("复制完整指令", task.Instructions, fullFeedback));
        fields.Add(fullFeedback);

        foreach (var part in task.Handoffs ?? [])
        {
            var feedback = Label("", 13);
            var body = new StackPanel { Spacing = 10 };
            var ready = !string.IsNullOrWhiteSpace(part.EmployeeId);
            var summary = Label("", 15);
            void RefreshTitle(bool saved, bool changed = false) => summary.Text =
                $"{part.Name}  {part.EmployeeId}  ·  " + (changed ? "未保存" : saved ? "已交付" : ready ? "未交付" : "旧版交接");
            RefreshTitle(part.Result.Length != 0);
            var card = new Expander { Header = summary, Content = body, HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch, BorderThickness = new Thickness(0) };
            fields.Add(card);
            body.Children.Add(ReadOnlyText("岗位指令 · " + ModelName(part.Model), part.Instructions));
            body.Children.Add(CopyInstruction("复制岗位指令 · " + part.Name, part.Instructions, feedback));
            body.Children.Add(feedback);
            if (task.Status != "assigned" || !ready)
            {
                if (!ready) body.Children.Add(Label("旧任务缺少员工编号，仅支持整单提交。", 13));
                body.Children.Add(ReadOnlyText("个人成果", part.Result.Length == 0 ? "无单独记录" : part.Result));
                continue;
            }

            var editor = Field("个人成果 · 可手工填写，清空后可由 ChatGPT 填入", part.Result, true);
            var delivery = new Delivery(part, editor, card);
            deliveries.Add(delivery);
            var save = ToolButton("保存个人成果 · " + part.Name, SaveGlyph);
            save.IsEnabled = false;
            editor.TextChanged += (_, _) =>
            {
                save.IsEnabled = delivery.Changed && !string.IsNullOrWhiteSpace(editor.Text);
                RefreshTitle(delivery.Saved.Length != 0, delivery.Changed);
            };
            var status = Label("", 13);
            save.Click += async (_, _) =>
            {
                if (Locked() || !delivery.Changed || string.IsNullOrWhiteSpace(editor.Text)) return;
                pending = true;
                editor.IsReadOnly = true;
                save.IsEnabled = false;
                status.Text = "保存中…";
                try
                {
                    await Write("deliver", new { id = task.Id, employeeId = part.EmployeeId, result = editor.Text });
                    delivery.Saved = editor.Text;
                    RefreshTitle(true);
                    status.Text = "已保存，整单尚未提交。";
                }
                catch (Exception ex) { status.Text = ex.Message; }
                finally
                {
                    pending = false;
                    editor.IsReadOnly = false;
                    save.IsEnabled = delivery.Changed;
                }
            };
            body.Children.Add(editor);
            body.Children.Add(Dispatch(part.Instructions, part.Model, editor));
            body.Children.Add(save);
            body.Children.Add(status);
        }

        using var session = new Scheduler(this, task, deliveries, () => pending);
        execution = session;
        fields.Insert(0, session.Panel);
        if (task.Status == "assigned")
        {
            var draft = Field("整单成果草稿", "", true);
            var feedback = Label("", 13);
            var merge = ActionButton("汇总已保存的个人成果", () =>
            {
                if (Locked()) return;
                var missing = deliveries.FirstOrDefault(d => d.Changed);
                if (missing != null)
                {
                    feedback.Text = $"请先保存 {missing.Handoff.Name} 的个人成果。";
                    missing.Card.IsExpanded = true;
                    missing.Editor.StartBringIntoView();
                    return;
                }
                var sections = deliveries.Where(d => !string.IsNullOrWhiteSpace(d.Saved))
                    .Select(d => $"### {d.Handoff.Name}\n{d.Saved}").ToArray();
                if (sections.Length == 0)
                {
                    feedback.Text = "暂时没有已保存的个人成果。";
                    return;
                }
                var text = string.Join("\n\n", sections);
                // Normalize line endings only for comparison, not for the user's draft.
                if (!draft.Text.ReplaceLineEndings("\n").EndsWith(text.ReplaceLineEndings("\n"), StringComparison.Ordinal))
                    draft.Text += (draft.Text.Length == 0 ? "" : "\n\n") + text;
                feedback.Text = $"已汇总 {sections.Length} 份已保存成果，请核对整单内容再提交。";
            });
            if (deliveries.Count > 0)
            {
                fields.Add(merge);
                fields.Add(feedback);
            }
            fields.Add(draft);
            await Form(task.Title, "提交结果", fields.ToArray(), () =>
            {
                var unsaved = deliveries.FirstOrDefault(d => d.Changed);
                if (unsaved != null)
                    throw new InvalidOperationException($"请先保存 {unsaved.Handoff.Name} 的个人成果。");
                return Write("submit", new { id = task.Id, result = draft.Text });
            }, Locked, () => draft.Text.Length > 0 || deliveries.Any(d => d.Changed));
            return;
        }
        var result = Field("已提交成果", task.Result, true);
        result.IsReadOnly = true;
        fields.Add(result);
        var experience = Field("验收结论与经验", task.Experience, true);
        var path = $"20-项目/xopc/经验/{task.Id}.md";
        fields.Add(experience);
        fields.Add(Label(path, 13));
        if (task.Status == "accepted")
        {
            experience.IsReadOnly = true;
            await Form(task.Title, "", fields.ToArray(), null);
            return;
        }
        await Form(task.Title, "验收并写入记忆", fields.ToArray(), async () =>
        {
            await Write("accept", new { id = task.Id, experience = experience.Text });
            Message.Text = "已写入 " + path;
            try
            {
                notes = await Core.Call<Note[]>(new { op = "load", root });
                project = null;
                Query.Text = "";
                Rebuild();
            }
            catch (Exception ex) { Message.Text += "。刷新记忆失败，请手动刷新。" + ex.Message; }
        }, dirty: () => experience.Text != task.Experience);
    }
}
