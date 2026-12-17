using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace XOpc;

public sealed partial class MainWindow
{
    private const string DefaultPrefix = "xopc";
    private const string PrefixError = "请输入 1–20 位小写字母或数字，组间可用单个连字符。";

    private static bool ValidAgentPart(string value, int limit) =>
        value.Length > 0 && value.Length <= limit && Regex.IsMatch(value, @"\A[a-z0-9]+(?:-[a-z0-9]+)*\z");

    private static string? NormalizePrefix(string? input)
    {
        if (string.IsNullOrEmpty(input)) return null;
        var value = input.EndsWith('-') ? input[..^1] : input;
        return ValidAgentPart(value, 20) ? value : null;
    }

    private record Preferences(bool Sidebar = true, bool Motion = true, string Theme = "ocean", string Appearance = "light",
        string RolePrefix = DefaultPrefix, string? LastWorkspace = null, bool CloseToTray = true, bool Ephemeral = false);
    private Preferences preferences = new();
    private static readonly string settingsPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "xopc", "settings.json");
    // Assembly versions include a revision, while GitHub tags use three parts.
    private static readonly Version Current = Version.Parse(
        typeof(App).Assembly.GetName().Version!.ToString(3));
    private const string Latest = "https://api.github.com/repos/xiongxianzhu/xopc/releases/latest";
    private const string Releases = "https://github.com/xiongxianzhu/xopc/releases";

    private void ReadPreferences()
    {
        try
        {
            if (File.Exists(settingsPath))
                preferences = JsonSerializer.Deserialize<Preferences>(File.ReadAllText(settingsPath)) ?? new();
            preferences = preferences with { RolePrefix = NormalizePrefix(preferences.RolePrefix) ?? DefaultPrefix };
        }
        catch (Exception)
        {
            Message.Text = "设置文件无法读取，已使用默认值。";
        }
    }

    private void SavePreferences(Preferences? pending = null)
    {
        string temp = settingsPath + "." + Guid.NewGuid().ToString("N");
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(settingsPath)!);
            File.WriteAllText(temp, JsonSerializer.Serialize(pending ?? preferences));
            File.Move(temp, settingsPath, true);
        }
        catch (Exception)
        {
            if (pending != null) throw new IOException("设置保存失败，请检查本机目录权限后重试。");
            Message.Text = "当前更改已生效，但无法保存设置，请检查本机目录权限。";
        }
    }

    private async void Settings(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        var prefix = Field("Agent 名称前缀", preferences.RolePrefix);
        var example = Label("", 13);
        void PreviewPrefix() => example.Text = NormalizePrefix(prefix.Text) is string value
            ? $"示例　{value}-architect　·　下次同步员工时生效" : PrefixError;
        prefix.TextChanged += (_, _) => PreviewPrefix();
        PreviewPrefix();
        var reset = ActionButton("恢复默认前缀 xopc", () => prefix.Text = DefaultPrefix);
        var sidebar = new ToggleSwitch { Header = "展开侧栏", IsOn = preferences.Sidebar };
        var tray = new ToggleSwitch { Header = "关闭窗口时最小化到系统托盘", IsOn = preferences.CloseToTray,
            OnContent = "保留在托盘，右键可退出", OffContent = "退出应用" };
        var ephemeral = new ToggleSwitch { Header = "使用临时 ChatGPT 会话", IsOn = preferences.Ephemeral,
            OnContent = "临时会话", OffContent = "持久会话" };
        var motion = new ToggleSwitch { Header = "界面动效", IsOn = preferences.Motion };
        var appearance = NormalizeAppearance(preferences.Appearance);
        var appearancePicker = AppearancePicker(appearance, value =>
        {
            appearance = value;
            ApplyAppearance(value);
        });
        var selected = PaletteFor(preferences.Theme);
        var palette = PalettePicker(selected, pick =>
        {
            selected = pick;
            ApplyPalette(pick.Id);
        });
        try
        {
            await Form("设置", "保存", [Label("外观", 17), appearancePicker,
                Label("主题色", 17), palette, sidebar, motion,
                Label(ui.AnimationsEnabled ? "系统关闭动画时，界面将直接切换。" : "系统动画已关闭，当前不播放动效。", 13),
                tray, ephemeral, Label("持久会话会在本机保留指令与结果，可从任务详情继续对话。临时模式只影响后续执行，不删除已有会话或运行记录。", 13),
                prefix, example, reset],
                () =>
                {
                    var value = NormalizePrefix(prefix.Text) ?? throw new ArgumentException(PrefixError);
                    var next = preferences with { Sidebar = sidebar.IsOn, Motion = motion.IsOn, Theme = selected.Id,
                        Appearance = appearance, RolePrefix = value, CloseToTray = tray.IsOn, Ephemeral = ephemeral.IsOn };
                    SavePreferences(next);
                    preferences = next;
                    SetSidebar(true);
                    ShowToast("已保存设置");
                    return Task.CompletedTask;
                });
        }
        finally
        {
            ApplyAppearance(preferences.Appearance);
            ApplyPalette(preferences.Theme);
        }
        ((Button)sender).Focus(FocusState.Programmatic);
    });

    private async void About(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        await Form("关于 xopc", "", [Label($"xopc   ·   {Current}", 22),
            Label("一人公司的本地工作台，在同一处组织员工、派发任务、验收成果与管理长期记忆。"),
            Label("Windows   ·   x64   ·   WinUI 3", 13), ReleaseButton()], null);
        ((Button)sender).Focus(FocusState.Programmatic);
    });

    private Button ReleaseButton()
    {
        var open = new Button { Content = "在浏览器中查看发布页" };
        open.Click += async (_, _) =>
        {
            try
            {
                if (await Launcher.LaunchUriAsync(new Uri(Releases))) return;
            }
            catch (Exception) { /* Display the fixed address if no browser can open it. */ }
            open.Content = Releases;
            ToolTipService.SetToolTip(open, Releases);
        };
        return open;
    }

    private static readonly HttpClient http = new(new HttpClientHandler
    {
        AllowAutoRedirect = false, UseCookies = false
    }) { Timeout = TimeSpan.FromSeconds(12), MaxResponseContentBufferSize = 1024 * 1024 };

    private static async Task<string> FetchLatest(CancellationToken token)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, Latest);
        request.Headers.UserAgent.ParseAdd($"xopc/{Current}");
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        using var response = await http.SendAsync(request, token);
        if (response.StatusCode == HttpStatusCode.NotFound) return "暂无已发布版本。";
        response.EnsureSuccessStatusCode();
        using var json = JsonDocument.Parse(await response.Content.ReadAsStringAsync());
        var tag = json.RootElement.GetProperty("tag_name").GetString() ?? "";
        if (!Regex.IsMatch(tag, @"\A[vV]?[0-9]+\.[0-9]+\.[0-9]+\z") ||
            !Version.TryParse(tag.TrimStart('v', 'V'), out var remote))
            return "无法识别发布版本号，请查看发布页。";
        return remote > Current ? $"发现新版本 {remote}，请前往发布页查看。" : "已是最新版本。";
    }

    private async void CheckUpdate(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        using var cancel = new CancellationTokenSource();
        var status = Label("正在检查更新…");
        var retry = ToolButton("重新检查", RefreshGlyph);
        bool fetching = false;
        async Task Check()
        {
            if (fetching) return;
            fetching = true;
            retry.IsEnabled = false;
            status.Text = "正在检查更新…";
            try { status.Text = await FetchLatest(cancel.Token); }
            catch (OperationCanceledException) { status.Text = "检查超时，请稍后重试。"; }
            catch (Exception) { status.Text = "检查失败，请确认网络连接或稍后重试。"; }
            finally { fetching = false; retry.IsEnabled = true; }
        }
        var active = Check();
        retry.Click += (_, _) => { if (!fetching) active = Check(); };
        await Form("检查更新", "", [Label($"本机版本 {Current}"), status, retry, ReleaseButton()], null);
        cancel.Cancel();
        await active;
        CheckVersion.Focus(FocusState.Programmatic);
    });
}
