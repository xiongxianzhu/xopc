using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private sealed partial class Scheduler
    {
        private readonly TextBlock archiveNotice = new()
        {
            Style = Skin("AlertLabel"), TextWrapping = TextWrapping.Wrap
        };

        private static string Usage(Worker worker)
        {
            static string Count(ulong? value) => value?.ToString("N0") ?? "未提供";
            return $"Token · 输入 {Count(worker.InputTokens)}（含缓存 {Count(worker.CachedInputTokens)}）" +
                $" · 输出 {Count(worker.OutputTokens)}";
        }

        private static string Time(long seconds) => seconds is > 0 and <= 253402300799
            ? DateTimeOffset.FromUnixTimeSeconds(seconds).ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss")
            : "未提供";

        private static string Finished(JobRun run) =>
            run.FinishedAt > 0 ? " · " + Time(run.FinishedAt) : "";

        private static string ArchiveWarning(JobRun run) => string.IsNullOrWhiteSpace(run.ArchiveError)
            ? "" : $"归档失败，请在关闭应用前另存成果。重启后可能只能看到较早记录。\n{run.ArchiveError}";

        private bool MatchesSnapshot(JobRun run)
        {
            var staff = task.Handoffs ?? [];
            return run.TaskId == task.Id && run.Mode == task.EffectiveMode && !string.IsNullOrWhiteSpace(run.RunId)
                && staff.Length > 0 && run.Events != null && run.Workers?.Length == staff.Length
                && run.Workers.Select(w => w.EmployeeId).Distinct().Count() == staff.Length
                && run.Workers.Zip(staff).All(pair =>
                    !string.IsNullOrWhiteSpace(pair.First.EmployeeId) &&
                    pair.First.EmployeeId == pair.Second.EmployeeId &&
                    pair.First.Name == pair.Second.Name &&
                    (pair.First.Model ?? "") == (pair.Second.Model ?? ""));
        }

        // History never drives the live run pointer or retry/cancel controls.
        private Expander BuildHistory()
        {
            var body = new StackPanel { Spacing = 10 };
            var history = new Expander
            {
                Header = "运行历史", Content = body, BorderThickness = new Thickness(0),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch
            };
            var reload = ToolButton("刷新历史", RefreshGlyph);
            var content = new StackPanel { Spacing = 8 };
            body.Children.Add(reload);
            body.Children.Add(content);
            async Task Load()
            {
                if (!reload.IsEnabled || lifetime.IsCancellationRequested) return;
                reload.IsEnabled = false;
                content.Children.Clear();
                content.Children.Add(Label("正在读取归档…", 13));
                try
                {
                    var runs = await Core.Call<JobRun[]>(new { op = "run", action = "history", root, id = task.Id }, "history");
                    if (lifetime.IsCancellationRequested || owner.root != root) return;
                    content.Children.Clear();
                    if (runs.Length == 0)
                    {
                        content.Children.Add(Label("当前任务暂无已归档的运行。", 13));
                        return;
                    }
                    if (runs.Any(r => !MatchesSnapshot(r) || r.Status is "running" or "queued"))
                        throw new IOException("归档与任务快照不一致，请检查工作区。");

                    var rounds = new ComboBox { Header = "执行轮次 · 最新在前", HorizontalAlignment = HorizontalAlignment.Stretch };
                    var detail = new StackPanel { Spacing = 10 };
                    foreach (var run in runs)
                        rounds.Items.Add($"{Time(run.FinishedAt)} · {Describe(run.Status)} · {run.RunId}");
                    content.Children.Add(rounds);
                    content.Children.Add(detail);
                    rounds.SelectionChanged += (_, _) =>
                    {
                        detail.Children.Clear();
                        if (rounds.SelectedIndex < 0 || lifetime.IsCancellationRequested) return;
                        RenderHistory(runs[rounds.SelectedIndex], detail);
                    };
                    rounds.SelectedIndex = 0;
                }
                catch (Exception ex)
                {
                    if (lifetime.IsCancellationRequested) return;
                    content.Children.Clear();
                    content.Children.Add(Label("无法读取运行历史。" + ex.Message, 13));
                }
                finally { reload.IsEnabled = true; }
            }
            history.Expanding += async (_, _) => await Load();
            reload.Click += async (_, _) => await Load();
            return history;
        }

        private void RenderHistory(JobRun run, StackPanel detail)
        {
            detail.Children.Add(Label($"{ModeFor(run.Mode).Name} · {Describe(run.Status)}{Finished(run)}"));
            if (ArchiveWarning(run).Length > 0) detail.Children.Add(Label(ArchiveWarning(run), 13));
            var log = new StackPanel { Spacing = 6 };
            foreach (var e in run.Events.OrderByDescending(e => e.Seq))
            {
                var name = run.Workers.FirstOrDefault(w => w.EmployeeId == e.EmployeeId)?.Name ?? "调度";
                log.Children.Add(Label($"{Time(e.At)}   {name}   {Core.DisplayStatus(e.Message)}", 13));
            }
            detail.Children.Add(new ScrollViewer { MaxHeight = 165, Content = log });
            foreach (var worker in run.Workers)
            {
                var part = task.Handoffs!.First(h => h.EmployeeId == worker.EmployeeId);
                var row = new WorkerRow(part, null);
                row.Refresh(worker);
                if (task.Status != "assigned" || !deliveries.ContainsKey(worker.EmployeeId))
                    row.Adopt.Visibility = Visibility.Collapsed;
                else
                {
                    row.Adopt.Content = "采纳此轮成果为个人草稿";
                    row.Adopt.Click += (_, _) => AdoptIntoDraft(worker, row);
                }
                detail.Children.Add(row.Card);
            }
        }
    }
}
