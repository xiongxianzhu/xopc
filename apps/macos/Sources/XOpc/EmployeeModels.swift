import SwiftUI

struct ModelTool: Identifiable {
    let id: String
    let name: String
    var native: Bool { ["codex", "claude", "gemini"].contains(id) }

    static let all = [
        ModelTool(id: "codex", name: "ChatGPT"),
        ModelTool(id: "claude", name: "Claude Code"),
        ModelTool(id: "gemini", name: "Gemini CLI"),
        ModelTool(id: "cursor", name: "Grok Build"),
        ModelTool(id: "trae", name: "TRAE（含 CN）"),
        ModelTool(id: "workbuddy", name: "WorkBuddy"),
        ModelTool(id: "zcode", name: "ZCode"),
        ModelTool(id: "qoder", name: "Qoder"),
        ModelTool(id: "antigravity", name: "Antigravity")
    ]
}

extension Form {
    fileprivate func modelError(_ value: String, optional: Bool) -> String? {
        if value.isEmpty { return optional ? nil : "请填写模型 ID，或选择沿用默认。" }
        guard value.range(of: #"\A[A-Za-z0-9][A-Za-z0-9._:/-]{0,127}\z"#, options: .regularExpression) != nil else {
            return "以英文字母或数字开头，最多 128 位，可含 . _ - : /"
        }
        return nil
    }

    var employeeModelError: String? {
        if let error = modelError(model, optional: true) { return "默认模型 ID · " + error }
        for tool in ModelTool.all {
            if let value = toolModels[tool.id], let error = modelError(value, optional: false) {
                return tool.name + " · " + error
            }
        }
        return nil
    }
}

struct EmployeeModels: View {
    @Binding var form: Form
    @LocalState private var expanded = false
    @LocalState private var drafts: [String: String] = [:]
    @FocusState private var focus: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("默认模型 ID").font(.headline)
            field("默认模型 ID", value: $form.model, optional: true)
            Text("留空或工具不支持指定模型时，跟随主智能体或客户端默认设置。")
                .font(.callout).foregroundStyle(.secondary)
            Button {
                expanded.toggle()
            } label: {
                HStack(spacing: 6) {
                    Label("高级配置", systemImage: expanded ? "chevron.down" : "chevron.right")
                    if !form.toolModels.isEmpty { Text("\(form.toolModels.count) 项") }
                }
            }
            .buttonStyle(Pill(active: expanded))
            .accessibilityValue(expanded ? "已展开" : "已收起")
            if expanded {
                Text("原生员工配置需重新同步。标注「仅偏好」的工具不写入原生模型设置。")
                    .font(.callout).foregroundStyle(.secondary)
                ForEach(ModelTool.all) { tool in toolRow(tool) }
            }
        }
    }

    private func field(_ title: String, value: Binding<String>, optional: Bool) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            TextField(optional ? "跟随主智能体" : "输入模型 ID", text: value)
                .textFieldStyle(.plain).accessibilityLabel(title)
                .focused($focus, equals: title).padding(12)
                .modifier(WritingSurface(focused: focus == title, radius: 22))
            if let error = form.modelError(value.wrappedValue, optional: optional) {
                Text(error).font(.callout).foregroundStyle(.orange)
            }
        }
    }

    private func toolRow(_ tool: ModelTool) -> some View {
        let value = form.toolModels[tool.id]
        let custom = value != nil && value != "inherit"
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(tool.name).font(.headline)
                if !tool.native { Text("仅偏好").font(.callout).foregroundStyle(.secondary) }
                Spacer()
                Button("沿用默认") { set(tool, nil) }.buttonStyle(Pill(active: value == nil))
                Button("指定 ID") {
                    if !custom { set(tool, drafts[tool.id] ?? "") }
                }.buttonStyle(Pill(active: custom))
                Button("跟随主智能体") { set(tool, "inherit") }.buttonStyle(Pill(active: value == "inherit"))
            }
            if custom {
                field(tool.name + " 模型 ID", value: Binding(
                    get: { form.toolModels[tool.id] ?? "" },
                    set: { form.toolModels[tool.id] = $0 }
                ), optional: false)
            }
        }.padding(12).pane(18).accessibilityElement(children: .contain)
    }

    private func set(_ tool: ModelTool, _ value: String?) {
        if let old = form.toolModels[tool.id], old != "inherit" { drafts[tool.id] = old }
        form.toolModels[tool.id] = value
    }
}
