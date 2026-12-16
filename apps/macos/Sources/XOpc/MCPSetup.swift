import SwiftUI

struct MCPSetup: View {
    let workspace: String?
    let projects: [String]
    @Environment(\.dismiss) private var dismiss
    @Environment(\.opcTheme) private var theme
    @Environment(\.colorScheme) private var scheme
    @LocalState private var format = MCPConfiguration.Format.codex
    @LocalState private var project = ""
    @LocalState private var writable = false
    @LocalState private var feedback = ""

    private let helper = MCPConfiguration.bundledCommand
    private let example = """
    用 xopc_list_employees 找到测试工程师或相近岗位，再用 xopc_get_employee 传入实际 id，读取职责、技能和公司规则。用 xopc_search_memory（{"query":"验收"}）查找相关笔记，通过 xopc_read_memory 按返回的 path 读取必要内容。沿用该岗位的要求，为当前项目编写一份验收清单，列出操作、预期结果和来源。资料不足请标明待确认项。只在对话中回答，不写文件。
    """

    @LocalState private var center = ClientCenter()
    @LocalState private var manual = false
    @LocalState private var removing: AIClient?

    private var root: String { workspace ?? "" }
    private var configured: Bool { root.hasPrefix("/") }
    private var invalid: String? {
        MCPConfiguration(workspace: root, project: project, writable: writable,
                         format: format, command: helper).projectError
    }
    private var count: Int { center.clients.filter { $0.installed == true }.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            header
            if !configured {
                Label("可扫描本机客户端。请先打开公司工作区，再接入或验证。", systemImage: "folder")
                    .foregroundStyle(.secondary)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if manual {
                        formats
                        if configured {
                            permissions
                            preview(root)
                            copyBlock("调用示例", example)
                        }
                    } else if let target = center.selected {
                        configuration(target)
                    } else {
                        directory
                    }
                }.padding(8).frame(maxWidth: .infinity, alignment: .leading)
            }.frame(height: configured ? 345 : 310)
                .id(manual ? "manual" : center.selected?.id ?? "clients")
            footer
        }
        .padding(20).frame(width: 652).background(Atmosphere())
        .disabled(center.writing)
        .interactiveDismissDisabled(center.writing)
        .onAppear { center.scan(root) }
        .onDisappear { center.invalidate() }
        .onChange(of: workspace) {
            project = ""
            writable = false
            manual = false
            center.scan(root)
        }
        .onChange(of: format) { feedback = "" }
        .onChange(of: center.selected?.id) {
            if center.selected == nil { writable = false; project = "" }
        }
        .onChange(of: project) { feedback = ""; if center.selected != nil { center.invalidate() } }
        .onChange(of: writable) { feedback = ""; if center.selected != nil { center.invalidate() } }
        .alert("确认断开 \(removing?.name ?? "")？", isPresented: Binding(
            get: { removing != nil }, set: { if !$0 { removing = nil } }
        ), presenting: removing) { client in
            Button("取消", role: .cancel) {}
            Button("确认断开", role: .destructive) { center.disconnect(client, root: root) }
        } message: { client in
            Text("将移除由 xopc 管理的用户级接入配置。请重新打开客户端确认变更。\n" + (client.path ?? ""))
        }
    }

    private var header: some View {
        HStack(spacing: 12) {
            if center.selected != nil || manual {
                IconButton("返回客户端列表", "chevron.left") {
                    manual = false
                    writable = false
                    project = ""
                    feedback = ""
                    center.back()
                    if center.clients.isEmpty { center.scan(root) }
                }.disabled(center.writing)
            } else {
                Image(systemName: "cable.connector").font(.title2).foregroundStyle(.white)
                    .frame(width: 42, height: 42).brandGlass(16)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(manual ? "手动配置" : center.selected?.name ?? "接入 AI 工具").font(.title2.bold())
                Text(configured ? root : "本地 MCP · stdio").lineLimit(1).truncationMode(.middle)
                    .foregroundStyle(.secondary).help(root)
            }
            Spacer()
            if !manual && center.selected == nil {
                Button("手动配置", systemImage: "chevron.left.forwardslash.chevron.right") { showManual() }
                    .buttonStyle(Pill()).disabled(center.writing)
                IconButton("重新扫描", "arrow.clockwise") { center.scan(root) }.disabled(center.busy)
            }
            IconButton("关闭接入面板", "xmark") { dismiss() }.keyboardShortcut(.cancelAction).disabled(center.writing)
        }
    }

    @ViewBuilder private var directory: some View {
        if !center.clients.isEmpty {
            Text("已检测到 \(count) 个客户端").font(.headline)
            ForEach(center.clients.filter { $0.installed == true }) { client in clientRow(client) }
            if count < center.clients.count {
                Text("未检测到").font(.headline).padding(.top, 6)
                ForEach(center.clients.filter { $0.installed != true }) { client in clientRow(client) }
            }
        } else if !center.busy {
            Text("暂未检测到客户端，可重新扫描或使用手动配置。").foregroundStyle(.secondary)
        }
    }

    private func clientRow(_ client: AIClient) -> some View {
        let auto = client.automatic == true
        let managed = client.managed == true
        let detected = client.installed == true
        return HStack(spacing: 12) {
            Image(systemName: managed ? "link" : detected ? "macwindow" : "app.dashed")
                .font(.system(size: 17)).foregroundStyle(theme.accent(scheme))
                .frame(width: 38, height: 38).background(theme.sample.opacity(0.11), in: Circle())
            VStack(alignment: .leading, spacing: 4) {
                Text(client.name).font(.headline)
                Text(client.status ?? (managed ? "由 xopc 管理" : auto ? "支持接入" : "手动配置"))
                    .font(.callout).foregroundStyle(.secondary)
                if managed && !client.canDisconnect {
                    Text("暂不能断开，请重新扫描客户端。").font(.caption)
                }
                if let evidence = client.evidence, !evidence.isEmpty {
                    Text(evidence).font(.caption).lineLimit(1).truncationMode(.middle).help(evidence)
                }
            }
            Spacer(minLength: 4)
            if managed {
                IconButton("断开 " + client.name, "minus.circle") { removing = client }
                    .disabled(!configured || !client.canDisconnect)
            }
            if managed || (auto && detected) {
                IconButton("检查本地 MCP 助手握手", "waveform.path.ecg") {
                    center.check(client, root: root, project: project, writable: writable)
                }.disabled(!configured || invalid != nil)
            }
            if auto && (detected || managed) {
                Button(managed ? "同步" : "接入") {
                    center.select(client)
                    if invalid == nil { center.prepare(root: root, project: project, writable: writable) }
                }.buttonStyle(Pill(active: true)).disabled(!configured)
            } else {
                IconButton("手动配置 " + client.name, "doc.text") { showManual(client) }
            }
        }.disabled(center.busy).padding(13).pane(18)
    }

    private func showManual(_ client: AIClient? = nil) {
        center.back()
        feedback = ""
        format = client == nil || client?.id == "codex" ? .codex : .standard
        manual = true
    }

    @ViewBuilder private func configuration(_ client: AIClient) -> some View {
        Label("将修改用户级配置，可能影响此客户端的其他项目。", systemImage: "person.crop.circle")
            .font(.headline)
        Text("本地接入使用下方实际路径，可能影响共用该配置的其他版本。请关闭目标工具后再写入。")
            .font(.callout).fixedSize(horizontal: false, vertical: true)
        if let path = client.path, !path.isEmpty {
            Text(path).font(.callout.monospaced()).textSelection(.enabled)
        }
        permissions
        if client.native == true {
            Toggle("同步为客户端原生员工", isOn: Binding(
                get: { center.native }, set: { center.native = $0 }
            )).toggleStyle(.switch)
            Text("仅生成在职员工入口，职责与技能按需读取。").font(.callout).foregroundStyle(.secondary)
        }
        if let invalid {
            Text(invalid).foregroundStyle(.orange)
        }
        if let plan = center.preview {
            Text("变更预览").font(.headline)
            Text(plan.summary).font(.callout.monospaced()).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                Spacer()
                Button(client.managed == true ? "确认同步" : "确认接入") {
                    center.apply(root: root, project: project, writable: writable)
                }.actionGlass().disabled(center.busy || invalid != nil || !configured)
            }
        }
    }

    private var footer: some View {
        HStack {
            if let action = center.working {
                ProgressView().controlSize(.small)
                Text(["scan":"正在扫描…", "preview":"正在生成预览…", "check":"正在验证助手握手…",
                      "apply":"正在写入配置…", "disconnect":"正在断开…"][action] ?? "处理中…")
            } else if let problem = center.error {
                Label(problem, systemImage: "exclamationmark.triangle").textSelection(.enabled)
            } else {
                Text(status).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
            }
            Spacer(minLength: 8)
            if center.selected != nil && center.preview == nil {
                Button("生成预览") { center.prepare(root: root, project: project, writable: writable) }
                    .buttonStyle(Pill()).disabled(center.busy || invalid != nil || !configured)
            }
        }.frame(minHeight: 38)
    }

    private var status: String {
        if manual { return feedback.isEmpty ? "请自行导入客户端。复制不会修改外部配置。" : feedback }
        if let message = center.message { return message }
        if center.selected == nil { return "扫描不会修改配置。仅在确认后写入。" }
        return center.preview == nil ? "权限已变更，请重新预览。" : "请滚动查看变更预览，核对后在末尾确认。"
    }

    private var formats: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                ForEach(MCPConfiguration.Format.allCases, id: \.self) { choice in
                    Button(choice.rawValue) { format = choice }
                        .buttonStyle(Pill(active: format == choice))
                }
            }
            if format == .codex {
                Text("将配置合并至 ChatGPT 本地执行器的 config.toml。已有 xopc 配置时替换该段，避免重复。")
            } else {
                Text("Claude Code、Gemini CLI、TRAE、WorkBuddy、ZCode、Qoder、Antigravity、Grok Build 可参考通用 JSON。部分客户端尚未核验，请按各自要求导入并保留现有服务。")
            }
            Text("ChatGPT 网页版需使用远程 MCP 服务或安全隧道，无法直接连接本地 stdio。").font(.callout).foregroundStyle(.secondary)
            Link("OpenAI 安全隧道指南", destination: URL(string: "https://developers.openai.com/api/docs/guides/secure-mcp-tunnels")!)
        }.fixedSize(horizontal: false, vertical: true)
    }

    private var permissions: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("访问范围").font(.headline)
                Spacer()
                Toggle("允许新建记忆", isOn: $writable).toggleStyle(.switch)
            }
            Text("项目筛选仅限制笔记搜索和读取。客户端仍可读取所有员工、团队、公司方向、目标、规则和技能提示词，内容可能发往模型服务。")
            Text(writable ? "仅可在 00-收件箱 新建笔记，不能覆盖已有文件。项目筛选不限制写入目录。" : "默认只读，未开放新建记忆。")
                .foregroundStyle(.secondary)
            if !projects.isEmpty {
                Text("记忆项目 · " + (project.isEmpty ? "全部" : project)).font(.callout.weight(.medium))
                ScrollView(.horizontal) {
                    HStack {
                        Button("全部项目") { project = "" }.buttonStyle(Pill(active: project.isEmpty))
                        ForEach(projects, id: \.self) { name in
                            Button(name) { project = name }.buttonStyle(Pill(active: project == name))
                        }
                    }.padding(4)
                }
            }
        }.fixedSize(horizontal: false, vertical: true).padding(16).pane(18, tint: theme.sample.opacity(0.075))
    }

    @ViewBuilder private func preview(_ workspace: String) -> some View {
        let config = MCPConfiguration(workspace: workspace, project: project, writable: writable,
                                      format: format, command: helper)
        if !FileManager.default.isExecutableFile(atPath: helper) {
            Label("当前应用包缺少可执行的 xopc-mcp，请使用完整安装版。", systemImage: "exclamationmark.triangle")
        }
        if let reason = config.projectError {
            Label(reason + "请重新选择项目。", systemImage: "exclamationmark.triangle")
                .fixedSize(horizontal: false, vertical: true)
        } else if let text = try? config.render() {
            copyBlock(writable ? "配置 · 允许新建" : "配置 · 只读", text)
        } else {
            Text("生成配置失败，请检查路径。")
        }
    }

    private func copyBlock(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(title).font(.headline)
                Spacer()
                IconButton("复制" + title, "doc.on.doc") {
                    NSPasteboard.general.clearContents()
                    feedback = NSPasteboard.general.setString(value, forType: .string) ? "已复制" + title : "复制失败，请手动选择内容。"
                }
            }
            Text(value).font(.system(size: 12, design: .monospaced)).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true).lineSpacing(3)
                .frame(maxWidth: .infinity, alignment: .leading).padding(12)
                .background(scheme == .dark ? graphiteCard : .white, in: RoundedRectangle(cornerRadius: 12))
        }
    }
}
