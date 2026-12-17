import SwiftUI

struct SidebarToggle: View {
    let library: Library
    @AppStorage("xopc.collapsed") private var collapsed = false
    @AppStorage("xopc.theme") private var theme = Theme.ocean

    var body: some View {
        if library.root != nil {
            IconButton(collapsed ? "展开侧栏" : "收起侧栏", "sidebar.left", .inline, shortcut: "⌃⌘S") {
                NotificationCenter.default.post(name: .toggleSidebar, object: nil)
            }
            .environment(\.opcTheme, theme)
            .disabled(library.busy)
        }
    }
}

struct Workspace: View {
    @Bindable var library: Library
    @Environment(\.colorScheme) private var scheme
    @FocusState private var focus: Field?
    @LocalState private var cursor: String?
    @AppStorage("xopc.collapsed") private var collapsed = false
    @AppStorage("xopc.motion") private var motion = true
    @Environment(\.accessibilityReduceMotion) private var reduced
    @LocalState private var panel: Panel?
    @LocalState private var gitPresented = false
    private var animate: Bool { motion && !reduced }
    private enum Field { case query, list, filename, editor }
    @AppStorage("xopc.theme") private var theme = Theme.ocean
    private var accent: Color { theme.accent(scheme) }

    var body: some View {
        VStack(spacing: 0) {
            if let message = library.warning {
                HStack {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    Text(message).textSelection(.enabled)
                    Spacer()
                    if let folder = library.root {
                        IconButton("重新加载", "arrow.clockwise") { library.load(folder) }
                    }
                    IconButton("关闭提示", "xmark") { library.warning = nil }
                }.buttonStyle(Pill()).padding(12).pane(20, tint: .orange.opacity(0.12)).padding(.bottom, 10)
            }
            if let folder = library.root {
                GeometryReader { proxy in
                    let width: CGFloat = proxy.size.width < 1060 ? 182 : 212
                    HStack(alignment: .top, spacing: 0) {
                        sidebar(folder).frame(width: width)
                            .frame(width: collapsed ? 0 : width, alignment: .trailing)
                            .opacity(collapsed ? 0 : 1)
                            .disabled(collapsed)
                            .allowsHitTesting(!collapsed)
                            .accessibilityHidden(collapsed)
                        HStack(spacing: 14) {
                            if library.page == .memory {
                                browser(folder).frame(width: proxy.size.width < 1060 ? 286 : 322)
                                    .transition(.opacity)
                                editor.frame(maxWidth: .infinity, maxHeight: .infinity).pane(25)
                                    .transition(.opacity.combined(with: .offset(x: 18)))
                            } else {
                                Office(l: library).transition(.opacity)
                            }
                        }
                        .padding(.leading, collapsed ? 49 : 14)
                        .animation(animate ? .easeInOut(duration: 0.2) : nil, value: library.page)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .animation(animate ? .smooth(duration: 0.29, extraBounce: 0) : nil, value: collapsed)
                    .overlay(alignment: .topLeading) { tools }
                }
            } else {
                welcome
            }
        }
        .padding(.horizontal, 14).padding(.bottom, 14).padding(.top, 8)
        .frame(minWidth: 960, minHeight: 550)
        .background(Atmosphere())
        .toast($library.notice)
        .tint(accent)
        .environment(\.opcTheme, theme)
        .sheet(isPresented: $gitPresented) {
            if let root = library.root {
                MemoryGitSheet(library: library, root: root)
                    .environment(\.opcTheme, theme).tint(accent)
            }
        }
        .sheet(item: $panel) { panel in
            Preferences(panel: panel, workspace: library.root, projects: library.counts.keys.filter { !$0.isEmpty }.sorted(),
                        hasEmployees: !library.company.employees.isEmpty)
        }
        .onReceive(NotificationCenter.default.publisher(for: .toggleSidebar)) { _ in
            if library.root != nil && panel == nil && !gitPresented { collapsed.toggle() }
        }
        .onReceive(NotificationCenter.default.publisher(for: .opcPanel)) { event in
            if panel == nil && !gitPresented { panel = event.object as? Panel }
        }
        .disabled(library.busy)
        .overlay {
            if library.busy && !gitPresented {
                ProgressView(library.localSkills.importing ? "正在导入技能…" : library.running ? "ChatGPT 正在执行任务…" : "正在读取工作区…").padding(26).pane(24, lifted: true)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            library.checkInbox()
            library.refreshCompanyIfChanged()
        }
        .task {
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(8)) } catch { return }
                if NSApp.isActive {
                    library.checkInbox()
                    library.refreshCompanyIfChanged()
                }
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .findMemory)) { _ in focus = .query }
        .onChange(of: library.revision) {
            cursor = library.selected?.path
            if library.creating { focus = .filename }
        }
    }

    private var tools: some View {
        VStack(spacing: 12) {
            if collapsed {
                Spacer()
                IconButton("关于 xopc", "info.circle") { panel = .about }
                IconButton("检查更新", "arrow.down.circle") { panel = .updates }
                IconButton("设置", "gearshape", shortcut: "⌘,") { panel = .settings }
            }
        }
            .padding(.leading, 7).padding(.vertical, 14)
            .animation(animate ? .smooth(duration: 0.25) : nil, value: collapsed)
    }

    private var welcome: some View {
        VStack(spacing: 18) {
            ZStack {
                RoundedRectangle(cornerRadius: 17).fill(theme.sample.opacity(0.72))
                    .frame(width: 65, height: 74).rotationEffect(.degrees(-16)).offset(x: -10, y: -4)
                Image(systemName: "square.stack.3d.up.fill")
                    .font(.system(size: 37, weight: .medium)).foregroundStyle(.white)
                    .frame(width: 68, height: 76).brandGlass(18)
                    .rotationEffect(.degrees(8)).offset(x: 7, y: 5)
            }.padding(.bottom, 12).accessibilityHidden(true)
            Text("打开公司工作区").font(.system(size: 30, weight: .semibold))
            Text("每个文件夹管理一家公司的员工、团队、任务和记忆。").foregroundStyle(.secondary).font(.title3)
            IconButton("选择文件夹", "folder", .primary, shortcut: "⌘O", action: library.choose)
                .keyboardShortcut(.defaultAction).padding(.top, 10)
        }.padding(.vertical, 52).padding(.horizontal, 60)
            .pane(38, lifted: true).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func sidebar(_ folder: String) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 3) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 29, height: 29)
                    .accessibilityHidden(true)
                Text("xopc").font(.system(size: 21, weight: .bold, design: .rounded)).foregroundStyle(accent)
                    .lineLimit(1).minimumScaleFactor(0.85)
                Spacer(minLength: 0)
                IconButton("设置", "gearshape", shortcut: "⌘,") { panel = .settings }
            }
            Button {
                library.navigate(.company, library.company.editor)
            } label: {
                HStack {
                    RoundAvatar(name: library.company.company, logo: library.company.logo, size: 34)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(library.company.company).font(.headline)
                        Text((folder as NSString).lastPathComponent).font(.caption).foregroundStyle(.secondary)
                    }.lineLimit(1)
                    Spacer(minLength: 0)
                    Image(systemName: "pencil").font(.caption).foregroundStyle(.secondary)
                }.padding(9)
            }.buttonStyle(Tile(selected: library.page == .company, floating: true))
                .accessibilityAddTraits(library.page == .company ? .isSelected : [])
                .help("编辑公司资料 · " + folder)
                .accessibilityLabel("编辑公司资料 · " + library.company.company)
            ScrollView {
                LazyVStack(spacing: 5) {
                    ForEach(Page.allCases.filter { $0 != .company }, id: \.self) { page in
                        Button { library.navigate(page) } label: {
                            sidebarItem(page.rawValue, icon: page.icon, selected: library.page == page)
                        }.buttonStyle(Tile(selected: library.page == page, radius: 24))
                            .accessibilityAddTraits(library.page == page ? .isSelected : [])
                    }
                    if library.page == .memory {
                        projectRow(nil, library.notes.count).padding(.top,12)
                        ForEach(library.counts.keys.sorted(), id: \.self) { name in
                            projectRow(name, library.counts[name] ?? 0)
                        }
                    }
                }
            }
            HStack(spacing: 6) {
                IconButton("切换目录", "folder", shortcut: "⌘O", action: library.choose)
                IconButton("重新加载", "arrow.clockwise", shortcut: "⌘R") { library.load(folder) }
                Spacer(minLength: 0)
                IconButton("检查更新", "arrow.down.circle") { panel = .updates }
                IconButton("关于 xopc", "info.circle") { panel = .about }
            }
        }.padding(.horizontal, 10).padding(.vertical, 14)
            .pane(27, tint: theme.sample.opacity(scheme == .dark ? 0.13 : 0.095), lifted: true)
    }

    private func sidebarItem(_ title: String, icon: String, selected: Bool, count: Int? = nil) -> some View {
        HStack(spacing: 10) {
            Image(systemName: icon)
                .font(.system(size: icon == "person.3" ? 14 : 16, weight: .medium))
                .symbolVariant(selected ? .fill : .none)
                .foregroundStyle(selected ? accent : .primary)
                .frame(width: 24, height: 24)
                .accessibilityHidden(true)
            Text(title)
                .font(.system(size: count == nil ? 14 : 13, weight: selected ? .semibold : .medium))
                .lineLimit(1)
            Spacer(minLength: 0)
            if let count {
                Text("\(count)").font(.caption.monospacedDigit()).fixedSize()
                    .foregroundStyle(.primary)
            }
        }
        .padding(.horizontal, 12)
        .frame(maxWidth: .infinity, minHeight: count == nil ? 42 : 36, alignment: .leading)
        .foregroundStyle(.primary)
    }

    private func projectRow(_ project: String?, _ count: Int) -> some View {
        let selected = library.project == project
        let label = project == "" ? "根目录" : project ?? "全部记忆"
        return Button { library.project = project } label: {
            sidebarItem(label, icon: project == nil ? "tray.full" : "folder", selected: selected, count: count)
        }.buttonStyle(Tile(selected: selected, radius: 24)).help(label).accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func browser(_ folder: String) -> some View {
        VStack(spacing: 12) {
            HStack {
                HStack(alignment: .center, spacing: 6) {
                    Image(systemName: focus == .query ? "magnifyingglass.circle.fill" : "magnifyingglass")
                        .foregroundStyle(focus == .query ? accent : .secondary)
                        .frame(width: 18, height: 22).accessibilityHidden(true)
                    TextField("搜索记忆", text: $library.query).textFieldStyle(.plain)
                        .focused($focus, equals: .query).frame(maxWidth: .infinity).frame(height: 22)
                    IconButton("清除搜索", "xmark.circle.fill", .inline) { library.query = "" }
                        .padding(.horizontal, -7)
                        .disabled(library.query.isEmpty).opacity(library.query.isEmpty ? 0 : 1)
                        .accessibilityHidden(library.query.isEmpty)
                }.padding(.horizontal, 12).frame(height: 36)
                    .pane(22, tint: focus == .query ? theme.sample.opacity(0.13) : nil)
                IconButton("刷新记忆", "arrow.clockwise") { library.load(folder, memoryOnly: true) }
                IconButton("Git 同步", "arrow.triangle.branch") { gitPresented = true }
                IconButton("新建记忆", "plus", .primary, shortcut: "⌘N", action: library.newNote)
            }.padding(.horizontal, 14).padding(.top, 16)
            if library.results.isEmpty {
                Spacer()
                Text(library.notes.isEmpty ? "还没有记忆" : "未找到匹配的记忆").foregroundStyle(.secondary)
                if !library.query.isEmpty { IconButton("清除搜索", "xmark.circle") { library.query = "" } }
                Spacer()
            } else {
                noteList
            }
        }
            .animation(animate ? .easeOut(duration: 0.16) : nil, value: library.results.map(\.path))
    }

    private var noteList: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 8) {
                    ForEach(library.results) { note in
                        let selected = library.selected?.path == note.path
                        Button { library.open(note) } label: {
                            VStack(alignment: .leading, spacing: 7) {
                                Text(note.title).font(.system(size: 15, weight: selected ? .bold : .semibold))
                                    .foregroundStyle(.primary)
                                Text(note.preview(library.query)).foregroundStyle(.secondary)
                                Text(note.path).font(.system(size: 12)).foregroundStyle(.secondary).truncationMode(.middle)
                            }.lineLimit(1).padding(14).frame(maxWidth: .infinity, alignment: .leading)
                                .contentShape(Rectangle())
                        }.buttonStyle(Tile(selected: selected, card: true, cursor: focus == .list && cursor == note.path))
                            .accessibilityAddTraits(selected ? .isSelected : [])
                            .help(note.path).id(note.path)
                    }
                }.padding(.horizontal, 10).padding(.vertical, 8)
            }.focusable().focused($focus, equals: .list).focusEffectDisabled()
                .onKeyPress(.downArrow) { move(1, proxy); return .handled }
                .onKeyPress(.upArrow) { move(-1, proxy); return .handled }
                .onKeyPress(.return) {
                    if let item = library.results.first(where: { $0.path == cursor }) { library.open(item) }
                    return .handled
                }
                .onChange(of: library.selected?.path) { proxy.scrollTo(library.selected?.path ?? "") }
        }
    }

    private func move(_ delta: Int, _ proxy: ScrollViewProxy) {
        guard !library.results.isEmpty else { return }
        let current = library.results.firstIndex { $0.path == cursor } ?? -1
        let next = min(library.results.count - 1, max(0, current + delta))
        cursor = library.results[next].path
        proxy.scrollTo(library.results[next].path)
    }

    @ViewBuilder private var editor: some View {
        if library.creating || library.selected != nil {
            VStack(alignment: .leading, spacing: 22) {
                HStack {
                    if library.creating {
                        TextField("相对路径，如 工作/计划.md", text: $library.filename)
                            .textFieldStyle(.plain).focused($focus, equals: .filename)
                            .padding(10).pane(22, tint: focus == .filename ? theme.sample.opacity(0.13) : nil)
                            .onSubmit { focus = .editor }
                    } else {
                        Text(library.selected?.path ?? "").lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                    }
                    Spacer()
                    Text(library.dirty || library.creating ? "未保存" : "已保存")
                        .foregroundStyle(.secondary).fixedSize()
                    IconButton("保存记忆", "checkmark", .primary, shortcut: "⌘S") { library.save() }.disabled(!library.dirty)
                }
                TextEditor(text: $library.draft).font(.system(size: 16)).lineSpacing(6)
                    .scrollContentBackground(.hidden).focused($focus, equals: .editor)
                    .padding(13).modifier(WritingSurface(focused: focus == .editor, radius: 17))
                    .autocorrectionDisabled().accessibilityLabel("记忆正文").id(library.revision)
                HStack {
                    Text("Markdown")
                    Spacer()
                    Text("\(library.draft.count) 字符")
                }.foregroundStyle(.secondary).font(.caption)
            }.padding(18)
        } else {
            VStack(spacing: 16) {
                Image(systemName: "doc.text").font(.largeTitle).foregroundStyle(accent)
                Text("这里还没有 Markdown 笔记").foregroundStyle(.secondary)
                IconButton("新建记忆", "plus", .primary, shortcut: "⌘N", action: library.newNote)
            }
        }
    }
}
