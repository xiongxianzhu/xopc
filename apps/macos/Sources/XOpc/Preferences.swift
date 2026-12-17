import SwiftUI

enum Panel: String, Identifiable {
    case settings = "设置", about = "关于 xopc", updates = "检查更新"
    var id: String { rawValue }
}

enum Release {
    static let installed = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.6.0"
    static let releases = URL(string: "https://github.com/xiongxianzhu/xopc/releases")!
    private static let endpoint = URL(string: "https://api.github.com/repos/xiongxianzhu/xopc/releases/latest")!

    // Only compare stable decimal versions, with an optional v prefix.
    static func components(_ tag: String) -> [Int]? {
        let text = tag.first == "v" || tag.first == "V" ? tag.dropFirst() : tag[...]
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3 else { return nil }
        var numbers = [Int]()
        for part in parts {
            guard part.utf8.allSatisfy({ (48...57).contains($0) }), let number = Int32(part) else { return nil }
            numbers.append(Int(number))
        }
        return numbers
    }

    private struct Entry: Decodable {
        let tag_name: String
        let prerelease: Bool?
        let draft: Bool?
    }

    static func check() async -> String {
        var request = URLRequest(url: endpoint, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        request.httpMethod = "GET"
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("xopc/\(installed)", forHTTPHeaderField: "User-Agent")
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            guard let http = response as? HTTPURLResponse else { return "无法读取发布信息，请重试。" }
            if http.statusCode == 404 { return "暂无已发布的稳定版本。" }
            guard http.statusCode == 200 else { return "检查失败（HTTP \(http.statusCode)），请稍后重试。" }
            guard let item = try? JSONDecoder().decode(Entry.self, from: data),
                  item.draft != true, item.prerelease != true,
                  let remote = components(item.tag_name), let local = components(installed) else {
                return "无法识别稳定版本，请查看发布页。"
            }
            return local.lexicographicallyPrecedes(remote)
                ? "发现新版本 \(item.tag_name)，可前往发布页下载。"
                : "已是最新版本。"
        } catch {
            return "无法连接 GitHub，请检查网络后重试。"
        }
    }
}

struct Preferences: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduced
    @Environment(\.colorScheme) private var scheme
    @AppStorage(AppAppearance.key) private var appearance = AppAppearance.light
    @AppStorage("xopc.theme") private var theme = Theme.ocean
    @AppStorage("xopc.motion") private var motion = true
    @AppStorage("xopc.collapsed") private var collapsed = false
    @AppStorage(Desktop.quitOnCloseKey) private var quitOnClose = false
    @AppStorage(SessionPolicy.key) private var ephemeral = false
    @LocalState private var checking = false
    @LocalState private var result = ""
    @LocalState private var connecting = false
    @LocalState private var prefix = AgentNaming.current
    @FocusState private var editingPrefix: Bool
    let panel: Panel
    let workspace: String?
    let projects: [String]
    var hasEmployees = false

    var body: some View {
        VStack(alignment: .leading, spacing: panel == .updates ? 20 : 14) {
            HStack(alignment: .top, spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 62, height: 62)
                VStack(alignment: .leading, spacing: 4) {
                    Text(panel.rawValue).font(.title2.bold())
                    Text((panel == .about ? "版本 " : "xopc  ·  版本 ") + Release.installed).foregroundStyle(.secondary)
                }.frame(minHeight: 62, alignment: .leading)
                if panel != .updates {
                    Spacer()
                    closeButton.background { if panel == .settings { SettingsInitialFocus() } }
                }
            }
            switch panel {
            case .settings:
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("外观").font(.headline)
                            HStack(spacing: 8) {
                                ForEach(AppAppearance.allCases, id: \.self) { option in
                                    Button {
                                        appearance = option
                                        option.apply()
                                    } label: {
                                        Label(option.title, systemImage: option.icon)
                                            .fontWeight(appearance == option ? .bold : .medium)
                                            .foregroundStyle(.primary)
                                            .frame(maxWidth: .infinity, minHeight: 40)
                                    }
                                    .buttonStyle(Tile(selected: appearance == option, radius: 21, card: true))
                                    .accessibilityAddTraits(appearance == option ? .isSelected : [])
                                }
                            }
                        }
                        ThemePicker(theme: $theme)
                        VStack(alignment: .leading, spacing: 6) {
                            HStack(spacing: 32) {
                                setting("界面动效", isOn: $motion)
                                setting("收起侧栏", isOn: $collapsed)
                            }
                            if reduced { Text("系统已启用减少动态效果，界面动效暂时关闭。").font(.caption) }
                        }.toggleStyle(.switch).padding(.horizontal, 16).padding(.vertical, 10).pane()
                        HStack(spacing: 8) {
                            Text("关闭窗口时").font(.headline).fixedSize()
                            closeOption("最小化到菜单栏", quit: false)
                            closeOption("退出应用", quit: true)
                        }
                        VStack(alignment: .leading, spacing: 6) {
                            setting("使用临时 ChatGPT 会话", isOn: $ephemeral).toggleStyle(.switch)
                            Text(SessionPolicy.notice(ephemeral)).font(.callout).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }.padding(.horizontal, 16).padding(.vertical, 10).pane()
                        prefixField
                    }
                }.frame(height: 450)
            case .about:
                Text("一人公司的本地工作台，管理团队、任务与记忆。")
            case .updates:
                if checking {
                    HStack { ProgressView().controlSize(.small); Text("正在检查 GitHub 稳定版本…") }
                } else {
                    Text(result).textSelection(.enabled)
                }
                Text("仅手动检查，不会自动下载或安装。").font(.caption).foregroundStyle(.secondary)
            }
            HStack {
                if panel == .settings {
                    Button("接入 AI 工具", systemImage: "cable.connector") {
                        savePrefix()
                        connecting = true
                    }
                        .disabled(AgentNaming.normalized(prefix) == nil)
                        .buttonStyle(Pill()).help("扫描客户端并预览本地 MCP 配置")
                } else if panel == .about {
                    Button("GitHub 发布页", systemImage: "arrow.up.right.square") {
                        NSWorkspace.shared.open(Release.releases)
                    }.buttonStyle(Pill()).help("在浏览器中打开 GitHub 发布页")
                } else {
                    IconButton("打开发布页", "arrow.up.right.square") { NSWorkspace.shared.open(Release.releases) }
                }
                Spacer()
                if panel == .updates {
                    IconButton("重新检查更新", "arrow.clockwise") { Task { await check() } }.disabled(checking)
                    closeButton
                }
            }
        }
        .padding(panel == .updates ? 26 : 20)
        .frame(width: panel == .settings ? 468 : panel == .about ? 380 : 440).background(Atmosphere())
        .environment(\.opcTheme, theme).tint(theme.accent(scheme))
        .sheet(isPresented: $connecting) {
            MCPSetup(workspace: workspace, projects: projects, hasEmployees: hasEmployees)
                .environment(\.opcTheme, theme).tint(theme.accent(scheme))
        }
        .onDisappear { if panel == .settings { savePrefix() } }
        .task { if panel == .updates { await check() } }
    }

    private func closeOption(_ title: String, quit: Bool) -> some View {
        Button { quitOnClose = quit } label: {
            Text(title).fontWeight(quitOnClose == quit ? .bold : .medium)
                .frame(maxWidth: .infinity, minHeight: 40)
        }
        .buttonStyle(Tile(selected: quitOnClose == quit, radius: 21, card: true))
        .accessibilityAddTraits(quitOnClose == quit ? .isSelected : [])
    }

    private var closeButton: some View {
        IconButton("关闭", "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
    }

    private var prefixField: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Agent 名称前缀").font(.headline)
            HStack {
                TextField("Agent 名称前缀", text: $prefix).textFieldStyle(.plain)
                    .focused($editingPrefix).padding(12)
                    .modifier(WritingSurface(focused: editingPrefix, radius: 22))
                    .onSubmit(savePrefix)
                    .onChange(of: editingPrefix) { _, focused in if !focused { savePrefix() } }
                IconButton("恢复默认前缀 xopc", "arrow.counterclockwise") {
                    prefix = AgentNaming.standard
                    savePrefix()
                }
            }
            if let value = AgentNaming.normalized(prefix) {
                Text("示例　\(value)-architect　·　下次同步员工时生效").foregroundStyle(.secondary)
            } else {
                Text("未保存。请输入 1–20 位小写字母或数字，组间可用单个连字符。")
            }
        }
    }

    private func savePrefix() {
        guard let value = AgentNaming.normalized(prefix) else { return }
        prefix = value
        UserDefaults.standard.set(value, forKey: AgentNaming.key)
    }

    private func setting(_ title: String, isOn: Binding<Bool>) -> some View {
        HStack {
            Text(title)
            Spacer()
            Toggle(title, isOn: isOn).labelsHidden().accessibilityLabel(title)
        }.frame(maxWidth: .infinity)
    }

    private func check() async {
        guard !checking else { return }
        checking = true
        result = await Release.check()
        checking = false
    }
}

// With keyboard navigation off, AppKit skips buttons and selects the first text field.
private struct SettingsInitialFocus: NSViewControllerRepresentable {
    final class Controller: NSViewController {
        private var appeared = false

        override func loadView() { view = NSView() }

        override func viewDidAppear() {
            super.viewDidAppear()
            guard !appeared, let window = view.window else { return }
            appeared = true
            if let editor = window.firstResponder as? NSTextView, editor.isFieldEditor {
                window.makeFirstResponder(nil)
            }
        }
    }

    func makeNSViewController(context: Context) -> Controller { Controller() }
    func updateNSViewController(_ controller: Controller, context: Context) {}
}

extension Notification.Name {
    static let opcPanel = Notification.Name("xopc.panel")
    static let toggleSidebar = Notification.Name("xopc.toggleSidebar")
}
