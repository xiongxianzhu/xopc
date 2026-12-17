using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace XOpc;

public sealed partial class MainWindow
{
    private static readonly (string Id, string Name)[] ModelTools =
    [
        ("codex", "ChatGPT"), ("claude", "Claude Code"), ("gemini", "Gemini CLI"),
        ("cursor", "Grok Build"), ("trae", "TRAE（含 CN）"), ("workbuddy", "WorkBuddy"),
        ("zcode", "ZCode"), ("qoder", "Qoder"), ("antigravity", "Antigravity")
    ];

    private static string ModelPreference(Staff staff, string tool)
    {
        var value = staff.ToolModels?.GetValueOrDefault(tool);
        if (string.IsNullOrWhiteSpace(value)) value = staff.Model;
        return string.IsNullOrWhiteSpace(value) || value == "inherit" ? "跟随主智能体" : value;
    }

    private sealed class EmployeeModels
    {
        internal StackPanel Panel { get; } = new() { Spacing = 8 };
        private readonly TextBox defaultModel;
        private readonly Dictionary<string, Func<string>> errors = new();
        private readonly Dictionary<string, string> initial;
        private readonly string originalDefault;
        internal string Default => defaultModel.Text.Trim();
        internal Dictionary<string, string> Overrides { get; }
        internal bool Changed => defaultModel.Text != originalDefault || Overrides.Count != initial.Count ||
            Overrides.Any(p => initial.GetValueOrDefault(p.Key) != p.Value);

        internal EmployeeModels(Staff? staff)
        {
            initial = staff?.ToolModels ?? new();
            Overrides = new(initial);
            originalDefault = staff?.Model is null or "inherit" ? "" : staff.Model;
            defaultModel = Field("默认模型 ID", originalDefault);
            defaultModel.PlaceholderText = "留空跟随主智能体";
            Panel.Children.Add(defaultModel);
            Panel.Children.Add(Validation("", defaultModel));
            var advanced = new StackPanel { Spacing = 10 };
            advanced.Children.Add(Label("原生员工需重新同步。仅偏好工具由客户端决定实际模型，WorkBuddy 需手动导入。", 13));
            foreach (var (id, name) in ModelTools)
                AddTool(advanced, id, name);
            Panel.Children.Add(new Expander
            {
                Header = "高级配置", Content = advanced, BorderThickness = new Thickness(0),
                HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch
            });
        }

        private TextBlock Validation(string key, TextBox field, StackPanel? editor = null)
        {
            var error = Label("", 13);
            error.Style = Skin("AlertLabel");
            errors.Add(key, () => editor?.Visibility == Visibility.Collapsed ? "" : error.Text);
            void Check()
            {
                var value = field.Text.Trim();
                error.Text = value.Length == 0 ? (key.Length == 0 ? "" : "请填写模型 ID，或选择沿用默认。") :
                    value == "inherit" ? (key.Length == 0 ? "跟随主智能体请留空。" : "请选择「跟随主智能体」。") :
                    Regex.IsMatch(value, @"\A[A-Za-z0-9][A-Za-z0-9._:/-]{0,127}\z") ? "" :
                    "以英文字母或数字开头，最多 128 位，可含 . _ - : /";
                error.Visibility = error.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
            }
            field.TextChanged += (_, _) => Check();
            Check();
            return error;
        }

        private void AddTool(StackPanel panel, string id, string name)
        {
            bool native = id is "codex" or "claude" or "gemini";
            panel.Children.Add(Label(native ? name : $"{name} · 仅偏好", 15));
            var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            panel.Children.Add(StaffChips(bar));
            var value = Overrides.GetValueOrDefault(id);
            var field = Field($"{name} 模型 ID", value == "inherit" ? "" : value ?? "");
            var editor = new StackPanel { Spacing = 4 };
            editor.Children.Add(field);
            editor.Children.Add(Validation(id, field, editor));
            panel.Children.Add(editor);
            void Select(string mode)
            {
                if (mode == "沿用默认") Overrides.Remove(id);
                else Overrides[id] = mode == "跟随主智能体" ? "inherit" : field.Text;
                editor.Visibility = mode == "指定 ID" ? Visibility.Visible : Visibility.Collapsed;
                foreach (var button in bar.Children.OfType<Button>()) Mark(button, mode);
            }
            foreach (var mode in new[] { "沿用默认", "指定 ID", "跟随主智能体" })
            {
                var button = ActionButton(mode, () => Select(mode));
                button.Padding = new Thickness(10, 8, 10, 8);
                bar.Children.Add(button);
            }
            field.TextChanged += (_, _) =>
            {
                if (editor.Visibility == Visibility.Visible) Overrides[id] = field.Text;
            };
            Select(string.IsNullOrEmpty(value) ? "沿用默认" : value == "inherit" ? "跟随主智能体" : "指定 ID");
        }

        internal Dictionary<string, string> Validated()
        {
            if (errors[""]() is { Length: > 0 } message) throw new ArgumentException("默认模型 ID · " + message);
            foreach (var (id, name) in ModelTools)
                if (errors[id]() is { Length: > 0 } error)
                    throw new ArgumentException($"高级配置 · {name} · {error}");
            return Overrides.ToDictionary(p => p.Key, p => p.Value.Trim());
        }
    }
}
