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

    private Button CopyInstruction(string label, string instruction, TextBlock feedback)
    {
        var copy = ToolButton(label, CopyGlyph);
        copy.Click += (_, _) =>
        {
            try
            {
                var data = new DataPackage();
                data.SetText(instruction);
                Clipboard.SetContent(data);
                feedback.Text = "";
                ShowToast("已复制指令，可粘贴到主会话执行");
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

        fields.Insert(0, SessionHistory(task, out var refreshSessions));

        // One explicit consent per dispatch. Only the exact, read-only snapshot is sent.
        StackPanel Dispatch(TextBox editor, Handoff? member = null)
        {
            var panel = new StackPanel { Spacing = 8 };
            var feedback = Label("", 13);
            var scope = member == null ? "整单" : member.Name;
            var model = member?.Model ?? "";
            var confirm = new CheckBox { Content = Label(
                $"我已核对{scope}指令、技能与引用内容，同意向 ChatGPT（{ModelName(model)}）发送该指令。可能消耗额度，只读环境仍可能读取本机资料。", 13) };
            var send = new Button { Content = member == null ? "执行整单" : "仅执行本岗位", IsEnabled = false };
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
                    var request = new Dictionary<string, object>
                    {
                        ["op"] = "dispatch", ["root"] = root!, ["id"] = task.Id,
                        ["instructions"] = member?.Instructions ?? task.Instructions,
                        ["single"] = member != null, ["model"] = model, ["ephemeral"] = preferences.Ephemeral
                    };
                    if (member != null) request["employeeId"] = member.EmployeeId;
                    var reply = await Core.Read<ExecutionReply>(request, null) ?? throw new InvalidOperationException("未收到执行结果");
                    editor.Text = reply.Result;
                    feedback.Text = reply.Warning;
                    ShowToast("已填入草稿，请核对后保存或提交");
                    editor.StartBringIntoView();
                }
                catch (Exception ex) { feedback.Text = ex.Message; }
                finally
                {
                    pending = false;
                    refreshSessions();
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

        if (task.DeliverySource == null)
        {
            var fullFeedback = Label("", 13);
            fields.Add(ReadOnlyText("整单指令", task.Instructions));
            fields.Add(CopyInstruction("复制完整指令", task.Instructions, fullFeedback));
            fields.Add(fullFeedback);
        }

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
            if (task.DeliverySource == null)
            {
                body.Children.Add(ReadOnlyText("岗位指令 · " + ModelName(part.Model), part.Instructions));
                body.Children.Add(CopyInstruction("复制岗位指令 · " + part.Name, part.Instructions, feedback));
                body.Children.Add(feedback);
            }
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
                    status.Text = "";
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
            body.Children.Add(Dispatch(editor, part));
            body.Children.Add(save);
            body.Children.Add(status);
        }

        using var session = task.DeliverySource == null ? new Scheduler(this, task, deliveries, () => pending, refreshSessions) : null;
        execution = session;
        if (session != null) fields.Insert(1, session.Panel);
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
                feedback.Text = "";
                ShowToast($"已汇总 {sections.Length} 份成果，请核对后提交");
            });
            if (deliveries.Count > 0)
            {
                fields.Add(merge);
                fields.Add(feedback);
            }
            if (task.DeliverySource == null) fields.Add(Dispatch(draft));
            fields.Add(draft);
            taskInProgress = Locked;
            try
            {
                await Form(task.Title, "提交结果", fields.ToArray(), () =>
                {
                    var unsaved = deliveries.FirstOrDefault(d => d.Changed);
                    if (unsaved != null)
                        throw new InvalidOperationException($"请先保存 {unsaved.Handoff.Name} 的个人成果。");
                    return Write("submit", new { id = task.Id, result = draft.Text });
                }, Locked, () => draft.Text.Length > 0 || deliveries.Any(d => d.Changed));
            }
            finally { taskInProgress = null; }
            return;
        }
        var result = Field("已提交成果", task.Result, true);
        result.IsReadOnly = true;
        fields.Add(result);
        var experience = Field("验收结论与经验", task.Experience, true);
        var path = ExperienceFile(task);
        if (task.Status == "accepted")
        {
            experience.IsReadOnly = true;
            fields.Add(experience);
            fields.Add(Label(path, 13));
            await Form(task.Title, "", fields.ToArray(), null);
            return;
        }
        var summaryConsent = new CheckBox { Content = Label("我同意将任务内容、总成果和员工成果发送到本机 ChatGPT 执行器，可能发送至外部模型并消耗额度。生成内容将追加到草稿，验收后才写入记忆。", 13) };
        var summarize = new Button { Content = "总结经验", IsEnabled = false };
        var summaryStatus = Label("", 13);
        summaryConsent.Click += (_, _) => summarize.IsEnabled = summaryConsent.IsChecked == true;
        summarize.Click += async (_, _) =>
        {
            if (Locked() || summaryConsent.IsChecked != true || task.Status != "submitted") return;
            pending = true;
            var workspace = root;
            var version = company.Version;
            summaryConsent.IsChecked = false;
            summaryConsent.IsEnabled = summarize.IsEnabled = false;
            summaryStatus.Text = "正在总结经验…";
            try
            {
                var reply = await Core.Read<ExecutionReply>(new
                {
                    op = "opc", action = "summarize", root = workspace, id = task.Id, version, ephemeral = preferences.Ephemeral
                }, null) ?? throw new InvalidOperationException("未收到总结结果");
                var generated = reply.Result.Trim();
                if (workspace != root || company.Version != version) throw new InvalidOperationException("工作区已变化，请重新打开任务。");
                if (generated.Length == 0) throw new InvalidOperationException("未生成经验，请重试或手动填写。");
                bool duplicate = experience.Text.ReplaceLineEndings("\n").EndsWith(generated.ReplaceLineEndings("\n"), StringComparison.Ordinal);
                if (!duplicate) experience.Text += (experience.Text.Length == 0 ? "" : "\n\n") + generated;
                summaryStatus.Text = reply.Warning;
                experience.StartBringIntoView();
                ShowToast(duplicate ? "草稿中已有相同总结" : "经验已追加到草稿，请核对后验收");
            }
            catch (Exception ex) { summaryStatus.Text = ex.Message; }
            finally { pending = false; refreshSessions(); summaryConsent.IsEnabled = true; }
        };
        fields.AddRange([summaryConsent, summarize, summaryStatus, experience, Label(path, 13)]);
        await Form(task.Title, "验收并写入记忆", fields.ToArray(), async () =>
        {
            await Write("accept", new { id = task.Id, experience = experience.Text });
            try
            {
                notes = await Core.Call<Note[]>(new { op = "load", root });
                project = null;
                Query.Text = "";
                Rebuild();
            }
            catch (Exception ex) { Message.Text = "刷新记忆失败，请手动刷新。" + ex.Message; }
        }, processing: Locked, dirty: () => experience.Text != task.Experience);
    }
}
