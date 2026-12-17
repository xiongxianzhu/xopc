using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace XOpc;

public sealed partial class MainWindow
{
    // Windows file paths cannot contain control characters. Escape the two
    // special TOML basic-string characters without escaping Unicode scalars.
    private static string TomlString(string value)
    {
        if (value.Any(char.IsControl)) throw new InvalidDataException("路径或项目名含控制字符。");
        return "\"" + value.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
    }

    private static string MemoryPermission(string project, bool editable)
    {
        if (!editable) return "只读。主会话可搜索和读取记忆，不能修改笔记。";
        var topics = project.Length == 0 ? "40-共享资源/xopc/" : $"20-项目/{project}/xopc/";
        return "说「记住…」时，主会话先搜索，再读取并更新范围内的已有笔记，不能新建或删除笔记。你自行创建的 Markdown 笔记会自动被发现。\n" +
            $"确认自动接入或同步时，xopc 会在 {topics} 补建缺少的用户偏好、项目决策、员工经验和团队经验笔记。手动接入请自行创建。";
    }

    private static string ClientConfig(string command, string workspace, string projectName, bool editable, string tool)
    {
        var args = new List<string> { "--workspace", workspace };
        if (tool.Length != 0) args.AddRange(["--client", tool]);
        if (projectName.Length > 0)
        {
            // Match Server::parse and leaf in apps/mcp/src/tools.rs (UTF-8 bytes).
            if (Encoding.UTF8.GetByteCount(projectName) > 255 || projectName.Trim() != projectName ||
                projectName.StartsWith('.') || projectName.EndsWith('.') ||
                projectName.StartsWith("--", StringComparison.Ordinal) ||
                projectName.IndexOfAny("/\\:*?\"<>|".ToCharArray()) >= 0 || projectName.Any(char.IsControl))
                throw new InvalidDataException("此项目名不能用作命令行参数，请检查项目名。");
            args.Add("--project");
            args.Add(projectName);
        }
        if (editable) args.Add("--allow-edit");
        if (tool == "codex")
            return "[mcp_servers.xopc]\ncommand = " + TomlString(command) +
                "\nargs = [" + string.Join(", ", args.Select(TomlString)) + "]";
        return JsonSerializer.Serialize(new { mcpServers = new { xopc = new { command, args } } },
            new JsonSerializerOptions { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
    }

    private async void ConnectAI(object sender, RoutedEventArgs args) => await Run(async () =>
    {
        var chosenRoot = root;
        var workspace = string.IsNullOrEmpty(chosenRoot) ? "" : Path.GetFullPath(chosenRoot);
        if (workspace.Length == 0)
        {
            var scanOnly = new ClientCenter(this, workspace, []);
            await scanOnly.Show([Label("可只读扫描本机客户端。请先打开工作区，再接入 AI 工具。", 13)], null);
            ((Button)sender).Focus(FocusState.Programmatic);
            return;
        }
        var command = Path.Combine(AppContext.BaseDirectory, "xopc-mcp.exe");
        var client = new ComboBox { Header = "客户端", HorizontalAlignment = HorizontalAlignment.Stretch,
            ItemsSource = ModelTools.Select(t => t.Name).Append("通用 MCP").ToArray(), SelectedIndex = 0 };
        var projects = notes.Select(n => n.Project).Where(p => !string.IsNullOrWhiteSpace(p))
            .Distinct(StringComparer.Ordinal).OrderBy(p => p, StringComparer.CurrentCulture).ToArray();
        var scope = new ComboBox { Header = "记忆访问范围", HorizontalAlignment = HorizontalAlignment.Stretch };
        scope.Items.Add("整个工作区");
        foreach (var p in projects) scope.Items.Add("项目 · " + p);
        scope.SelectedIndex = 0;

        var edit = new ToggleSwitch { Header = "允许整理已有记忆", IsOn = false, OffContent = "只读", OnContent = "允许整理" };
        var access = Label("", 13);
        string Project() => scope.SelectedIndex <= 0 ? "" : projects[scope.SelectedIndex - 1];
        bool Editable() => edit.IsOn;
        var hint = Label("", 13);
        var feedback = Label("", 13);
        var config = ReadOnlyText("配置预览", "");
        var example = ReadOnlyText("接入后可向 AI 发送的示例", "");
        var copyConfig = ToolButton("复制 MCP 配置", CopyGlyph);
        var copyExample = ToolButton("复制示例", CopyGlyph);
        string generated = "", prompt = "";
        void Update()
        {
            feedback.Text = "";
            generated = prompt = "";

            bool editable = Editable();
            var name = Project();
            access.Text = MemoryPermission(name, editable);
            copyConfig.IsEnabled = copyExample.IsEnabled = false;
            config.Text = example.Text = "";
            if (client.SelectedIndex < 0 || scope.SelectedIndex < 0) return;
            var tool = client.SelectedIndex >= 0 && client.SelectedIndex < ModelTools.Length ? ModelTools[client.SelectedIndex].Id : "";
            bool codex = tool == "codex";
            hint.Text = codex
                ? "将 TOML 段合并到 ChatGPT 本地执行器的 config.toml。已有同名段请核对后更新，勿重复添加。"
                : $"请将 mcpServers.xopc 合并到 {client.SelectedItem} 的本地 MCP 设置。此为通用 JSON 模板，具体入口、格式与兼容性待客户端实测。";
            try
            {
                generated = ClientConfig(command, workspace, name, editable, tool);
                prompt = "请调用 xopc_list_teams 和 xopc_list_employees 概览团队与岗位，使用 xopc_get_team 和 xopc_get_employee 核对首个团队和员工（如有）。通过 xopc_search_memory 搜索“验收”，如有结果，使用 xopc_read_memory 读取第一条并标注相对路径。请按所选岗位的职责与技能整理一份验收清单，列出可验证的交付物和待确认项。"
                    + (editable ? "当我说「记住」时，请先搜索并读取范围内的相关笔记，再更新合适的已有笔记。无匹配请告诉我，不要新建或删除笔记。" : "只读，不写入。");
                config.Header = $"{(editable ? "整理已有记忆" : "只读")}  ·  {(codex ? "TOML" : "JSON")}";
                config.Text = generated;
                example.Text = prompt;
                copyConfig.IsEnabled = copyExample.IsEnabled = true;
            }
            catch (Exception ex) { feedback.Text = ex.Message; }
        }
        void Copy(string text, string label)
        {
            if (root != chosenRoot || text.Length == 0)
            {
                feedback.Text = "工作区已改变，请重新打开接入面板。";
                return;
            }
            try
            {
                var data = new DataPackage();
                data.SetText(text);
                Clipboard.SetContent(data);
                feedback.Text = "";
                ShowToast(label + "已复制，配置仍需手动导入客户端");
            }
            catch (Exception ex) { feedback.Text = "复制失败。" + ex.Message; }
        }
        client.SelectionChanged += (_, _) => Update();
        copyConfig.Click += (_, _) => Copy(generated, "配置");
        copyExample.Click += (_, _) => Copy(prompt, "示例");
        Update();

        var manual = new StackPanel { Spacing = 10 };
        foreach (var control in new UIElement[] { client, scope, edit, access, hint, config, copyConfig, feedback, example, copyExample })
            manual.Children.Add(control);
        AddEmployeeExport(manual, client);
        var fallback = new Expander
        {
            Header = "手动接入 · 复制配置、示例与岗位资料",
            Content = manual, HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch, BorderThickness = new Thickness(0)
        };
        var fields = new List<UIElement>
        {
            Label("本地 MCP · stdio", 17),
            Label(workspace, 13),
            Label("普通 ChatGPT 网页无法直接使用本机 stdio，需要另行配置受保护的远程 MCP 服务或安全隧道。切换工作区后，已导入的客户端仍指向原目录。", 13)
        };
        if (!File.Exists(command))
            fields.Add(Label("未找到随附的 xopc-mcp.exe。请确认程序目录完整后再连接。", 13));
        fields.AddRange([
            Label("原生角色只为在职员工创建入口。职责与技能由客户端通过 MCP 动态读取。", 13),
            Label("MCP 权限授予整个客户端。项目筛选仅限制记忆范围，员工与团队资料、公司方向、目标、规则和技能提示词不受限制。", 13),
            Label("配置包含本机路径。客户端可能将读到的内容发送给模型服务，请只授权可信客户端，先检查敏感信息。", 13)]);
        var center = new ClientCenter(this, workspace, projects);
        void PermissionsChanged()
        {
            center.Invalidate();
            Update();
        }
        scope.SelectionChanged += (_, _) => PermissionsChanged();
        edit.Toggled += (_, _) => PermissionsChanged();
        await center.Show(fields, fallback);
        ((Button)sender).Focus(FocusState.Programmatic);
    });
}
