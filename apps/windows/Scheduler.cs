using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed record JobRun(string RunId, string TaskId, string Mode, string Status,
        Worker[] Workers, RunEvent[] Events, long FinishedAt = 0, string ArchiveError = "");
    private sealed record Worker(string EmployeeId, string Name, string Status, int Attempt,
        string Result, string Error, string ThreadId, long Pid, string Model = "",
        ulong? InputTokens = null, ulong? OutputTokens = null, ulong? CachedInputTokens = null);
    private static string ModelName(string model) => string.IsNullOrWhiteSpace(model) ? "沿用 ChatGPT 本地执行器默认配置" : model;
    private sealed record RunEvent(long Seq, long At, string EmployeeId, string Message);

    // One view per task. Rust owns terminal snapshots. Only explicit adoption fills drafts.
    private sealed partial class Scheduler : IDisposable
    {
        private readonly MainWindow owner;
        private readonly string root;
        private readonly Assignment task;
        private readonly Func<bool> manualBusy;
        private readonly Action refreshSessions;
        private readonly Dictionary<string, Delivery> deliveries;
        private readonly Dictionary<string, WorkerRow> rows = new();
        private readonly CancellationTokenSource lifetime = new();
        private readonly StackPanel events = new() { Spacing = 6 };
        private readonly ScrollViewer eventScroll = new() { MaxHeight = 185 };
        private readonly TextBlock heading = Label("读取执行状态…", 17);
        private readonly TextBlock message = Label("", 13);
        private readonly CheckBox consent = new();
        private readonly Button start = new() { Content = "开始自动调度", Style = Skin("PrimaryAction") };
        private readonly Button cancel = new() { Content = "取消运行" };
        private readonly Button refresh = ToolButton("刷新运行状态", RefreshGlyph);
        private JobRun? current;
        private bool loading, writing, unknown;
        private int generation;
        private long lastSequence = -1;
        private bool Active => current?.Status is "running" or "queued";
        public bool Locked => writing || Active || (loading && current == null);
        public StackPanel Panel { get; } = new() { Spacing = 10 };

        public Scheduler(MainWindow owner, Assignment task, List<Delivery> editors, Func<bool> manualBusy, Action refreshSessions)
        {
            this.owner = owner;
            this.task = task;
            this.manualBusy = manualBusy;
            this.refreshSessions = refreshSessions;
            root = owner.root!;
            deliveries = editors.DistinctBy(d => d.Handoff.EmployeeId)
                .ToDictionary(d => d.Handoff.EmployeeId);
            Panel.Children.Add(BuildHistory());
            if (task.Status != "assigned") return;
            Panel.Children.Add(Label("自动调度  ·  " + ModeFor(task.EffectiveMode).Name, 20));
            if (deliveries.Count == 0 || task.Handoffs == null || deliveries.Count != task.Handoffs.Length ||
                task.Handoffs.Any(h => string.IsNullOrWhiteSpace(h.Instructions)))
            {
                Panel.Children.Add(Label("历史任务没有完整、唯一的员工编号，请复制指令手工执行。", 13));
                return;
            }
            string plan = task.EffectiveMode switch
            {
                "lead" => $"负责人 {task.Lead} 先执行，结果交其余成员并行处理。",
                "sequence" or "custom" => "按下列成员顺序执行，前序成果随指令交给后续成员。",
                "review" => "第一位成员交付初稿后，其余成员分别收到初稿并独立复核。",
                _ => "各岗位独立执行，最多同时运行三人。"
            };
            Panel.Children.Add(Label(plan, 14));
            var snapshots = new StackPanel { Spacing = 8 };
            foreach (var part in task.Handoffs)
                snapshots.Children.Add(ReadOnlyText($"{part.Name} · {part.EmployeeId} · {ModelName(part.Model)}", part.Instructions));
            Panel.Children.Add(new Expander
            {
                Header = $"核对 {deliveries.Count} 份岗位指令", Content = snapshots,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch, BorderThickness = new Thickness(0)
            });
            consent.Content = Label("我已核对各岗位指令、模型、技能和引用经验，同意通过独立的 ChatGPT 本地执行器进程发送至模型服务，并按上述方式交接成果。可能产生模型费用或消耗额度，只读环境仍可能读取本机资料。终态记录含成果，以明文保存在工作区 .xopc/runs，分享前请检查敏感信息。", 13);
            consent.Click += (_, _) => UpdateButtons();
            start.Click += async (_, _) => await Request(current == null ? "start" : "retry");
            cancel.Click += async (_, _) => await Request("cancel");
            refresh.Click += async (_, _) => await Request("poll", manualRefresh: true);
            Panel.Children.Add(heading);
            Panel.Children.Add(Label("实时事件 · 最新在前", 16));
            eventScroll.Content = events;
            Panel.Children.Add(eventScroll);
            Panel.Children.Add(consent);
            Panel.Children.Add(start);
            Panel.Children.Add(cancel);
            Panel.Children.Add(refresh);
            Panel.Children.Add(message);
            Panel.Children.Add(archiveNotice);
            Panel.Children.Add(Label("执行期间请保持窗口打开。重启后可查看已归档的终态，运行中断不会自动续跑。请人工核对并采纳个人成果。", 13));
            string? previous = null;
            foreach (var part in task.Handoffs)
            {
                string? dependency = task.EffectiveMode switch
                {
                    "lead" => task.Lead,
                    "review" => task.Handoffs[0].EmployeeId,
                    "custom" or "sequence" => previous,
                    _ => null
                };
                string? upstream = dependency != null && deliveries.TryGetValue(dependency, out var entry)
                    ? $"{entry.Handoff.Name} · {dependency}" : null;
                previous = part.EmployeeId;
                var row = new WorkerRow(part, upstream);
                rows.Add(part.EmployeeId, row);
                row.Adopt.Click += (_, _) => Adopt(part.EmployeeId);
                Panel.Children.Add(row.Card);
            }
            _ = Request("poll");
        }

        private void Adopt(string employeeId)
        {
            if (manualBusy() || writing || unknown || lifetime.IsCancellationRequested) return;
            var worker = current?.Workers.FirstOrDefault(w => w.EmployeeId == employeeId);
            if (worker?.Status != "succeeded" || string.IsNullOrWhiteSpace(worker.Result)) return;
            AdoptIntoDraft(worker, rows[employeeId]);
        }

        private void AdoptIntoDraft(Worker worker, WorkerRow row)
        {
            if (task.Status != "assigned" || owner.root != root || manualBusy() || writing ||
                lifetime.IsCancellationRequested || worker.Status != "succeeded" || string.IsNullOrWhiteSpace(worker.Result) ||
                !deliveries.TryGetValue(worker.EmployeeId, out var delivery)) return;
            delivery.Card.IsExpanded = true;
            if (delivery.Editor.Text.Length > 0)
            {
                row.Notice.Text = "已有个人成果，未覆盖。请核对后手动复制合并，或清空个人草稿再采纳。";
                return;
            }
            delivery.Editor.Text = worker.Result;
            row.Notice.Text = "";
            owner.ShowToast("已填入个人草稿，尚未保存");
            delivery.Editor.StartBringIntoView();
        }

        private void UpdateButtons()
        {
            heading.Text = unknown ? "执行状态待核对" : current == null ? (loading ? "读取执行状态…" : "尚未运行") :
                $"{Describe(current.Status)}    {current.Workers.Count(w => w.Status == "succeeded")} / {deliveries.Count} 人完成{Finished(current)}";
            bool retry = current?.Workers.Any(w => w.Status is "failed" or "blocked" or "cancelled") == true;
            var canStart = !Active && !unknown && (current == null || retry);
            consent.Visibility = start.Visibility = canStart ? Visibility.Visible : Visibility.Collapsed;
            start.Content = current == null ? "开始自动调度" : "仅重试未成功岗位";
            consent.IsEnabled = !loading && !writing;
            start.IsEnabled = canStart && consent.IsChecked == true && !loading && !writing;
            cancel.Visibility = Active ? Visibility.Visible : Visibility.Collapsed;
            cancel.IsEnabled = !writing;
            refresh.Visibility = unknown || (current != null && !Active) ? Visibility.Visible : Visibility.Collapsed;
            refresh.IsEnabled = !writing && !loading;
        }

        private void ClearRun()
        {
            current = null;
            archiveNotice.Text = "";
            consent.IsChecked = false;
            events.Children.Clear();
            lastSequence = -1;
            foreach (var row in rows.Values) row.Clear();
        }

        private async Task Request(string action, bool manualRefresh = false)
        {
            bool poll = action == "poll";
            if (lifetime.IsCancellationRequested || owner.root != root || writing || (poll && loading)) return;
            // Only a manual terminal refresh can follow a newer run from disk.
            // Scheduled polls and offline active runs remain bound to their run ID.
            if (poll && manualRefresh && !Active) ClearRun();
            if (!poll)
            {
                if (manualBusy()) { message.Text = "请先等待当前手工操作完成。"; return; }
                if (action == "cancel" ? !Active : !start.IsEnabled || consent.IsChecked != true) return;
                consent.IsChecked = false;
                writing = true;
                message.Text = action == "cancel" ? "已请求取消，等待岗位停止…" : "正在调度…";
            }
            // A cancellation supersedes any in-flight poll.
            int ticket = ++generation;
            loading = poll;
            UpdateButtons();
            try
            {
                var request = new Dictionary<string, object>
                {
                    ["op"] = "run", ["root"] = root, ["id"] = task.Id, ["action"] = action
                };
                if (current != null) request["runId"] = current.RunId;
                if (action is "start" or "retry")
                {
                    request["version"] = owner.company.Version;
                    request["ephemeral"] = owner.preferences.Ephemeral;
                    // Match the immutable preview exactly, including employee order.
                    request["approved"] = new
                    {
                        mode = task.EffectiveMode,
                        lead = task.Lead ?? "",
                        staff = task.Handoffs!.Select(h => new
                        {
                            employeeId = h.EmployeeId, name = h.Name, model = h.Model ?? "", instructions = h.Instructions
                        }).ToArray()
                    };
                }
                var response = await Core.Read<JobRun>(request, "run");
                if (ticket != generation || lifetime.IsCancellationRequested || owner.root != root) return;
                if (response == null)
                {
                    bool expired = !poll || current != null;
                    ClearRun();
                    if (expired) throw new IOException("没有找到本次运行，请重新核对。");
                }
                else
                {
                    if (!MatchesSnapshot(response) ||
                        (current != null && action != "retry" && response.RunId != current.RunId))
                    {
                        ClearRun();
                        throw new IOException("返回的任务或岗位与本次运行不符，已停止更新。");
                    }
                    bool wasActive = Active;
                    current = response;
                    if (!Active && (wasActive || action is "start" or "retry")) refreshSessions();
                    archiveNotice.Text = ArchiveWarning(response);
                    foreach (var worker in response.Workers) rows[worker.EmployeeId].Refresh(worker);
                    // Prepend in sequence order, retaining the reader’s position in older events.
                    var offset = eventScroll.VerticalOffset;
                    var previousTop = events.Children.FirstOrDefault() as FrameworkElement;
                    foreach (var entry in response.Events.OrderBy(e => e.Seq))
                    {
                        if (entry.Seq <= lastSequence) continue;
                        var time = DateTimeOffset.FromUnixTimeSeconds(entry.At).ToLocalTime();
                        var person = deliveries.TryGetValue(entry.EmployeeId, out var d)
                            ? d.Handoff.Name + " · " + entry.EmployeeId : "调度";
                        events.Children.Insert(0, Label($"{time:HH:mm:ss}   {person}   {Core.DisplayStatus(entry.Message)}", 13));
                        if (events.Children.Count > 256) events.Children.RemoveAt(events.Children.Count - 1);
                        lastSequence = entry.Seq;
                    }
                    if (offset > 1 && previousTop != null && events.Children.Contains(previousTop)
                        && events.Children[0] != previousTop)
                    {
                        eventScroll.UpdateLayout();
                        var added = previousTop.TransformToVisual(events).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
                        eventScroll.ChangeView(null, offset + added, null, true);
                    }
                }
                unknown = false;
                message.Text = Active ? "执行中，需取消请点击「取消运行」。" :
                    current == null ? "核对内容并确认后方可启动。" : "结果仅供预览，不会自动提交。";
            }
            catch (Exception ex)
            {
                if (ticket != generation || lifetime.IsCancellationRequested) return;
                unknown = true;
                message.Text = ex.Message + " 请先重新获取状态。";
            }
            finally
            {
                if (ticket == generation && !lifetime.IsCancellationRequested)
                {
                    writing = loading = false;
                    UpdateButtons();
                    if (Active && !unknown) _ = Next(ticket, lifetime.Token);
                }
            }
        }

        private async Task Next(int ticket, CancellationToken token)
        {
            try { await Task.Delay(750, token); }
            catch (OperationCanceledException) { return; }
            if (ticket == generation && !token.IsCancellationRequested) await Request("poll");
        }

        public void Dispose()
        {
            generation++;
            lifetime.Cancel();
            lifetime.Dispose();
        }

        private static string Describe(string status) => status switch
        {
            "queued" => "◷ 等待", "running" => "◉ 运行中", "succeeded" => "● 已完成",
            "failed" => "！失败", "cancelled" => "■ 已取消", "blocked" => "Ⅱ 阻塞",
            _ => "未知状态"
        };

        private sealed class WorkerRow
        {
            public Grid Card { get; } = new() { Style = Skin("GlassCard"), Padding = new Thickness(14), CornerRadius = new CornerRadius(18) };
            public Button Adopt { get; } = new() { Content = "采纳为个人草稿", Visibility = Visibility.Collapsed };
            public TextBlock Notice { get; } = Label("", 13);
            private readonly TextBlock state = Label("◷ 等待调度", 14);
            private readonly TextBlock process = Label("", 13);
            private readonly TextBlock error = Label("", 13);
            private readonly TextBox output = ReadOnlyText("执行结果", "");
            private Worker? last;

            private readonly string? dependsOn;

            public WorkerRow(Handoff handoff, string? upstream)
            {
                dependsOn = upstream;
                var panel = new StackPanel { Spacing = 6 };
                error.Style = Skin("AlertLabel");
                output.Visibility = Visibility.Collapsed;
                panel.Children.Add(Label($"{handoff.Name}    ·    {handoff.EmployeeId}", 16));
                foreach (var element in new UIElement[] { state, process, error, output, Adopt, Notice })
                    panel.Children.Add(element);
                Card.Children.Add(panel);
            }

            public void Clear()
            {
                last = null;
                state.Text = "◷ 等待调度";
                process.Text = error.Text = output.Text = Notice.Text = "";
                output.Visibility = Adopt.Visibility = Visibility.Collapsed;
            }

            public void Refresh(Worker worker)
            {
                if (last == worker) return;
                last = worker;
                state.Text = Describe(worker.Status) + (worker.Attempt > 0 ? $"   ·   第 {worker.Attempt} 次" : "");
                process.Text = $"{ModelName(worker.Model)}\n{Usage(worker)}\nPID {(worker.Pid > 0 ? worker.Pid.ToString() : "—")}    ·    线程 {(string.IsNullOrEmpty(worker.ThreadId) ? "—" : worker.ThreadId)}";
                var reason = Core.DisplayStatus(worker.Error);
                error.Text = worker.Status == "blocked" && dependsOn != null
                    ? $"等待前置岗位 {dependsOn}。{reason}" : reason;
                output.Text = worker.Result;
                output.Visibility = string.IsNullOrEmpty(worker.Result) ? Visibility.Collapsed : Visibility.Visible;
                Adopt.Visibility = worker.Status == "succeeded" && !string.IsNullOrWhiteSpace(worker.Result)
                    ? Visibility.Visible : Visibility.Collapsed;
                Notice.Text = "";
            }
        }
    }
}
