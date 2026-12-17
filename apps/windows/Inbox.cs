using System;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;

namespace XOpc;

public sealed partial class MainWindow
{
    private const string InboxName = "00-收件箱";
    private bool backgrounded, inboxPending, checkingInbox;
    private long workspaceEpoch;

    private void ObserveInbox()
    {
        Activated += (_, args) =>
        {
            if (args.WindowActivationState == WindowActivationState.Deactivated)
            {
                backgrounded = true;
                return;
            }
            if (!backgrounded) return;
            backgrounded = false;
            inboxPending = root != null;
            CheckInboxWhenIdle();
            RefreshTasksIfChanged();
        };
        Closed += (_, _) => { closing = true; workspaceEpoch++; };
    }

    // Coalesce activations. A modal form, save or directory switch gets priority.
    private async void CheckInboxWhenIdle()
    {
        if (!inboxPending || checkingInbox || busy || closing || backgrounded || root == null) return;
        inboxPending = false;
        checkingInbox = true;
        long epoch = workspaceEpoch;
        string workspace = root;
        var before = notes;
        try
        {
            // Rust enforces the workspace and link boundary. Never reload the
            // whole library or replace the editor's source snapshot here.
            var found = await Core.Call<Note[]>(new { op = "inbox", root = workspace });
            if (found.Length == 0 || closing || epoch != workspaceEpoch || root != workspace) return;
            var merged = await Task.Run(() =>
            {
                var paths = before.Select(n => n.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);
                var additions = found.Where(n => n.Project == InboxName &&
                    n.Path.StartsWith(InboxName + "/", StringComparison.Ordinal) &&
                    n.Path.EndsWith(".md", StringComparison.OrdinalIgnoreCase) && paths.Add(n.Path)).ToArray();
                return additions.Length == 0 ? before :
                    before.Concat(additions).OrderBy(n => n.Path, StringComparer.Ordinal).ToArray();
            });
            if (closing || epoch != workspaceEpoch || root != workspace) return;
            if (busy || !ReferenceEquals(before, notes)) { inboxPending = true; return; }
            if (ReferenceEquals(before, merged)) return;
            notes = merged;
            Rebuild(preserveView: true);
        }
        catch (Exception ex)
        {
            // A disconnected drive must not erase an open draft or replace a
            // user-initiated action's status. Retry on the next activation.
            Debug.WriteLine($"Inbox refresh skipped ({ex.GetType().Name})");
        }
        finally
        {
            checkingInbox = false;
            if (inboxPending && !closing) DispatcherQueue.TryEnqueue(CheckInboxWhenIdle);
        }
    }
}
