import SwiftUI

private struct StaffRowButton: ButtonStyle {
    @Environment(\.isFocused) private var focused
    @LocalState private var hovered = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(Rectangle())
            .opacity(configuration.isPressed ? 0.68 : hovered ? 0.88 : 1)
            .overlay(alignment: .leading) {
                if focused {
                    Image(systemName: "arrowtriangle.right.fill")
                        .font(.system(size: 9)).foregroundStyle(.tint).padding(.leading, 4)
                        .allowsHitTesting(false).accessibilityHidden(true)
                }
            }
            .onHover { hovered = $0 }
    }
}

struct Office: View {
    @Bindable var l: Library
    @Environment(\.colorScheme) private var scheme
    @FocusState private var focus: String?
    @LocalState private var addingMember = false
    @LocalState private var lastHire: TimeInterval = 0
    @Environment(\.accessibilityReduceMotion) private var reduced
    @AppStorage(AgentNaming.key) private var prefix = AgentNaming.standard
    @AppStorage("xopc.motion") private var motion = true
    private var animate: Bool { motion && !reduced }
    private var c: Company { l.company }
    @Environment(\.opcTheme) private var theme
    private var accent: Color { theme.accent(scheme) }
    private var current: Job? { c.tasks.first { $0.id == l.form.id } }
    private var mode: String { l.form.action }
    private var editing: Bool { !mode.isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            HStack {
                if editing && l.page != .company {
                    IconButton("返回", "chevron.left") { l.navigate(l.page) }
                }
                if l.page == .home && !c.logo.isEmpty {
                    RoundAvatar(name: c.company, logo: c.logo, size: 48).padding(.trailing, 5)
                }
                VStack(alignment: .leading, spacing: 5) {
                    if l.page == .home {
                        Text(Date.now.formatted(.dateTime.month().day().weekday().locale(Locale(identifier: "zh_CN"))))
                            .font(.callout.weight(.medium)).foregroundStyle(accent)
                    }
                    Text(l.page == .home ? c.company : l.page.rawValue)
                        .font(.system(size: 27, weight: .bold, design: .rounded)).lineLimit(1)
                    if l.page == .skills {
                        Text("~/.agents/skills").font(.callout.monospaced()).foregroundStyle(.secondary)
                            .help(l.localSkills.directory ?? "~/.agents/skills")
                    }
                    if l.page == .staff && !editing {
                        Text("员工是按岗位分工的子智能体（Sub Agent），可独立执行任务或加入团队。")
                            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer()
                if editing {
                    if l.officeDirty { Text("未保存").foregroundStyle(.secondary) }
                    if mode != "done" {
                        if ["assign", "submit", "accept"].contains(mode) {
                            Button(l.form.submitLabel, action: submit).actionGlass().disabled(l.submittingRun)
                        } else {
                            IconButton(l.form.submitLabel, mode == "employee" && l.form.id.isEmpty ? "person.badge.plus" : "checkmark", .primary, action: submit)
                        }
                    }
                } else if l.page == .skills {
                    refreshSkills
                    Button("导入技能", systemImage: "square.and.arrow.down") { l.localSkills.chooseImport(in: l) }
                        .buttonStyle(Pill(active: true)).disabled(l.localSkills.scanning)
                        .help("仅导入可信来源的技能目录或 ZIP，不运行脚本")
                } else if l.page != .jobs || !c.tasks.isEmpty {
                    IconButton(createTitle, "plus", .primary) {
                        switch l.page {
                        case .staff: l.navigate(.staff, Form(action: "employee", category: l.staffCategory ?? .general))
                        case .teams: l.navigate(.teams, Form(action: "team"))
                        default: newTask()
                        }
                    }
                }
            }.frame(minHeight: l.page == .jobs ? 40 : nil)
            if !editing && l.page != .home { filters.padding(8).pane(26) }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if editing { detail } else { overview }
                }.padding(.bottom, 20).padding(.horizontal, 9).padding(.top, 5)
            }
            .id(l.page.rawValue + mode + l.form.id)
            .transition(.asymmetric(
                insertion: .opacity.combined(with: .offset(x: editing ? 26 : -12)),
                removal: .opacity.combined(with: .offset(x: editing ? 26 : -12))))
            .animation(animate ? .easeInOut(duration: 0.17) : nil, value: l.category)
            .animation(animate ? .easeOut(duration: 0.14) : nil, value: l.filter)
        }
        .animation(animate ? .smooth(duration: 0.24) : nil, value: l.page.rawValue + mode + l.form.id)
        .buttonStyle(Pill()).padding(.horizontal, 20).padding(.top, 14).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func submit() {
        focus = l.form.missing
        l.commit()
    }

    private var createTitle: String {
        switch l.page { case .staff: "自建员工"; case .teams: "新建团队"; default: "新建任务" }
    }

    func input(_ label: String, _ value: Binding<String>, multiline: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(label).font(.headline)
            Group {
                if multiline {
                    TextEditor(text: value).frame(minHeight: 125).scrollContentBackground(.hidden)
                        .accessibilityLabel(label)
                } else {
                    TextField("填写" + label, text: value).textFieldStyle(.plain)
                }
            }.font(.system(size: 15)).focused($focus, equals: label).padding(12)
                .modifier(WritingSurface(focused: focus == label, radius: multiline ? 20 : 24))
            if l.warning != nil && l.form.missing == label {
                Text("请填写" + label).foregroundStyle(.orange)
            }
        }.padding(.bottom, 6)
    }

    private var find: some View {
        HStack(alignment: .center, spacing: 6) {
            Image(systemName: focus == "搜索" ? "magnifyingglass.circle.fill" : "magnifyingglass")
                .foregroundStyle(focus == "搜索" ? accent : .secondary)
                .frame(width: 18, height: 22).accessibilityHidden(true)
            TextField(l.page == .skills || mode == "employee" ? "搜索技能名称或描述" : mode == "team" ? "搜索姓名或岗位" : "搜索", text: $l.filter).textFieldStyle(.plain)
                .focused($focus, equals: "搜索").frame(maxWidth: .infinity).frame(height: 22)
            IconButton("清除搜索", "xmark.circle.fill", .inline) { l.filter = "" }
                .padding(.horizontal, -7)
                .disabled(l.filter.isEmpty).opacity(l.filter.isEmpty ? 0 : 1)
                .accessibilityHidden(l.filter.isEmpty)
        }.padding(.horizontal, 14).frame(height: 36).background(accent.opacity(focus == "搜索" ? 0.18 : 0.065), in: Capsule())
    }

    private func matchingStaff(_ people: [Employee]) -> [Employee] {
        let query = l.filter.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return people }
        return people.filter { ($0.name + " " + $0.role).localizedCaseInsensitiveContains(query) }
    }

    private func classified(_ people: [Employee], by category: StaffCategory?) -> [Employee] {
        guard let category else { return people }
        return people.filter { ($0.category ?? .general) == category }
    }

    private var activeStaff: [Employee] { classified(matchingStaff(c.employees), by: l.staffCategory) }
    private var templates: [Employee] { classified(matchingStaff(c.templates), by: l.staffCategory) }

    private var hireAllButton: some View {
        let matches = templates
        let occupied = Set(c.employees.map { $0.role.trimmingCharacters(in: .whitespacesAndNewlines) })
        let ids = matches.filter { !occupied.contains($0.role.trimmingCharacters(in: .whitespacesAndNewlines)) }.map(\.id)
        let searching = !l.filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let label = matches.isEmpty ? "无匹配模板" : ids.isEmpty ? "已全部聘用" : "一键聘用 \(ids.count) 人"
        let scope = (l.staffCategory?.label ?? "全部分类") + (searching ? " · 当前搜索结果" : "")
        return Button(label) { l.hireTemplates(ids) }
            .buttonStyle(Pill(active: !ids.isEmpty))
            .disabled(ids.isEmpty)
            .help("聘用\(scope)中的内置模板，跳过已有在职员工的岗位")
            .accessibilityHint(scope + "，跳过已有在职员工的岗位")
    }

    private var staffFilters: some View {
        let employees: [Employee] = l.category == "内置" ? [] : matchingStaff(c.employees)
        let builtIn: [Employee] = l.category == "在职" ? [] : matchingStaff(c.templates)
        let people = employees + builtIn
        return HStack {
            Button("全部分类 \(people.count)") { l.staffCategory = nil }
                .buttonStyle(Pill(active: l.staffCategory == nil))
            ForEach(StaffCategory.allCases, id: \.self) { category in
                Button("\(category.label) \(classified(people, by: category).count)") { l.staffCategory = category }
                    .buttonStyle(Pill(active: l.staffCategory == category))
            }
            Spacer(minLength: 0)
            if !l.filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text("仅限搜索结果").font(.caption).foregroundStyle(.secondary)
            }
            hireAllButton
        }
    }

    private func newTask() {
        l.navigate(.jobs, Form(action: "assign"))
    }

    private func filterLabel(_ category: String) -> String {
        if l.page == .jobs {
            let count = category == "全部" ? c.tasks.count : c.tasks.count { $0.label == category }
            return "\(category) \(count)"
        }
        guard l.page == .staff else { return category }
        let count: Int
        switch category {
        case "内置": count = templates.count
        case "在职": count = activeStaff.count
        default: count = activeStaff.count + templates.count
        }
        return "\(category) \(count)"
    }

    private var filters: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                if l.page == .skills { Text("本机技能 · \(l.localSkills.items.count)").padding(.leading, 8) }
                ForEach(l.page == .staff ? ["全部","内置","在职"] : l.page == .jobs ? ["全部","待执行","待验收","已验收"] : [], id: \.self) { item in
                    Button(filterLabel(item)) { l.category = item }
                        .buttonStyle(Pill(active: item == l.category))
                }
                Spacer()
                find.frame(maxWidth: 220)
            }
            if l.page == .staff { staffFilters }
        }
    }

    private func matches(_ text: String) -> Bool { l.filter.isEmpty || text.localizedCaseInsensitiveContains(l.filter) }

    private func rowIdentity(_ title: String, _ caption: String, avatar: String? = nil) -> some View {
        HStack(spacing: 13) {
            if let avatar, !avatar.isEmpty {
                RoundAvatar(name: title, logo: avatar, size: 38, label: "员工头像").accessibilityHidden(true)
            } else {
                Text(String(title.prefix(1))).font(.headline).foregroundStyle(accent)
                    .frame(width: 38, height: 38).background(accent.opacity(0.11), in: Circle())
            }
            VStack(alignment: .leading, spacing: 5) {
                Text(title).font(.system(size: 15, weight: .semibold))
                Text(caption).foregroundStyle(.secondary)
            }.lineLimit(1)
            Spacer()
        }
    }

    private func row(_ title: String, _ caption: String, _ text: String, _ action: @escaping () -> Void) -> some View {
        let icons = ["编辑": "pencil", "查看": "eye"]
        let verb = icons[text] == nil ? "查看任务" : text
        return Button(action: action) {
            HStack(spacing: 13) {
                rowIdentity(title, caption)
                if icons[text] == nil { Text(text).foregroundStyle(accent) }
                Image(systemName: icons[text] ?? "chevron.right")
                    .font(.system(size: 15, weight: .medium)).foregroundStyle(accent)
                    .frame(width: 32, height: 32).accessibilityHidden(true)
            }.padding(14)
        }.buttonStyle(Tile(card: true))
            .help(verb + " · " + title)
            .accessibilityLabel([verb, title, caption, icons[text] == nil ? text : ""].joined(separator: " "))
    }

    private func staffRow(_ employee: Employee, template: Bool, skills: [String] = []) -> some View {
        let role = employee.name == employee.role ? [] : [employee.role]
        let title = ([employee.name] + role).joined(separator: " · ")
        let caption = (role + [(employee.category ?? .general).label] + skills).joined(separator: " · ")
        let edit = (template ? "编辑后聘用" : "编辑") + " · " + title
        return HStack(spacing: 8) {
            Button {
                l.navigate(.staff, template ? employee.hiringDraft : employee.editor)
            } label: {
                HStack {
                    rowIdentity(employee.name, caption, avatar: employee.avatar)
                    if !template {
                        Image(systemName: "pencil").foregroundStyle(accent).frame(width: 32, height: 32)
                    }
                }.padding(.leading, 14).padding(.vertical, 14)
            }.buttonStyle(StaffRowButton()).focusEffectDisabled().help(edit).accessibilityLabel(edit)
            if template {
                IconButton("直接聘用 · " + title, "person.badge.plus") {
                    // Inserting a hire can move a different template under the pointer.
                    let now = ProcessInfo.processInfo.systemUptime
                    guard now - lastHire > NSEvent.doubleClickInterval else { return }
                    lastHire = now
                    l.hire(employee)
                }
            } else {
                IconButton("解雇 · " + title, "person.badge.minus") { l.dismissEmployee(employee) }
            }
        }.padding(.trailing, 14).pane(18)
    }

    private var refreshSkills: some View {
        IconButton("刷新本机技能", "arrow.clockwise") { l.localSkills.refresh() }
            .disabled(l.localSkills.scanning)
    }

    @ViewBuilder private func skillList(binding: Bool) -> some View {
        let catalog = l.localSkills
        let local = catalog.items
        let installed = Set(local.map(\.id))
        let bound = Set(l.baseline.skillIds + l.form.skillIds)
        let snapshots = binding ? (c.skills ?? []).filter { bound.contains($0.id) && !installed.contains($0.id) } : []
        let saved = snapshots.filter { matches($0.name + " " + $0.prompt) }
        let missing = binding ? l.form.skillIds.filter { !installed.contains($0) && !l.baseline.skillIds.contains($0) } : []
        let visible = local.filter { matches($0.name + " " + $0.description) }
        if catalog.scanning {
            ProgressView("正在读取本机技能…").controlSize(.small)
        } else if let error = catalog.error {
            Label(error, systemImage: "exclamationmark.triangle").textSelection(.enabled)
        } else if visible.isEmpty && saved.isEmpty && missing.isEmpty {
            Text(!l.filter.isEmpty ? "没有匹配的技能" : binding ? "可在技能页导入本机技能。" : "尚未发现本机技能，可导入技能目录或 ZIP。")
                .foregroundStyle(.secondary)
        }
        ForEach(missing, id: \.self) { id in
            option(id, "本机技能不可用，请刷新或取消勾选。", id: id, selection: $l.form.skillIds)
        }
        ForEach(saved) { skill in
            let source = skill.id.hasPrefix("local:") ? "本机未找到，保留工作区快照" : "原有工作区技能"
            option(skill.name, source + " · " + String(skill.prompt.prefix(120)), id: skill.id, selection: $l.form.skillIds)
        }
        ForEach(visible) { skill in
            if binding {
                option(skill.name, skill.description, id: skill.id, selection: $l.form.skillIds)
            } else {
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(skill.name).font(.headline)
                        Text(skill.description).lineLimit(3).foregroundStyle(.secondary).help(skill.description)
                    }.textSelection(.enabled)
                    Spacer()
                    IconButton("在 Finder 中显示 " + skill.name + " 的 SKILL.md", "folder") {
                        catalog.reveal(skill)
                    }
                }.padding(15).pane(18)
            }
        }
    }

    @ViewBuilder private var overview: some View {
        switch l.page {
        case .skills:
            skillList(binding: false)
        case .staff:
            if l.category != "内置" {
                Text("在职员工 · \(activeStaff.count)").font(.headline)
                if activeStaff.isEmpty { Text(l.filter.isEmpty ? "可从内置模板聘用，或自建员工。" : "没有匹配的在职员工").foregroundStyle(.secondary) }
                ForEach(activeStaff) { e in
                    let names = (c.skills ?? []).filter { e.skillIds?.contains($0.id) == true }.map(\.name)
                    staffRow(e, template: false, skills: names)
                }
            }
            if l.category != "在职" {
                Text("内置模板 · \(templates.count)").font(.headline)
                if templates.isEmpty { Text("没有匹配的内置模板").foregroundStyle(.secondary) }
                ForEach(templates) { e in
                    staffRow(e, template: true)
                }
            }
        case .teams:
            if c.teams.isEmpty { Text("还没有团队，先加入员工再组队。") }
            ForEach(c.teams.filter { matches($0.name) }) { team in
                row(team.name, "\(team.members.count) 人 · 负责人 " + (c.employees.first { $0.id == team.lead }?.name ?? team.lead), "编辑") {
                    l.navigate(.teams, team.editor)
                }
            }
        case .jobs:
            let jobs = l.category == "全部" ? c.tasks : c.tasks.filter { $0.label == l.category }
            let visible = jobs.filter { matches($0.title + $0.brief) }
            if visible.isEmpty {
                VStack(spacing: 12) {
                    if c.tasks.isEmpty {
                        Text("还没有任务").font(.title3.bold())
                        Text(c.employees.isEmpty
                             ? "请先在员工页聘用员工。派单后，任务会显示在这里。"
                             : "在 xopc 中向员工或团队派单后，任务会显示在这里。")
                            .foregroundStyle(.secondary)
                        if c.employees.isEmpty {
                            Button("前往员工页", systemImage: "person.badge.plus") { l.navigate(.staff) }.actionGlass()
                        } else {
                            Text("开启「自动记录委派成果」后，客户端提交的成果会出现在「待验收」。")
                                .font(.callout).foregroundStyle(.secondary)
                            Button("新建任务", systemImage: "plus", action: newTask).actionGlass()
                        }
                    } else {
                        Text(jobs.isEmpty ? "暂无\(l.category)任务" : "没有匹配的任务").font(.title3.bold())
                        Button("查看全部任务") {
                            l.category = "全部"
                            l.filter = ""
                        }
                    }
                }.multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.vertical, 72)
            }
            ForEach(visible.reversed()) { job in
                row(job.title, c.owner(job), job.label) { l.inspect(job) }
            }
        default:
            let waiting = c.tasks.reversed().filter { $0.status == "submitted" }
            HStack(spacing: 12) {
                metric(.staff, c.employees.count)
                metric(.teams, c.teams.count)
                metric(.jobs, c.tasks.count)
            }.padding(.top, 6).padding(.bottom, 14)
            HStack(spacing: 8) {
                Circle().fill(Color(red: 0.84, green: 0.57, blue: 0.19)).frame(width: 7, height: 7)
                Text("待验收").font(.system(size: 15, weight: .semibold))
                Text("\(waiting.count)").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                Spacer()
                if waiting.isEmpty { Text("暂无待验收任务").font(.callout).foregroundStyle(.secondary) }
            }.padding(.horizontal, 2).padding(.vertical, 4)
            ForEach(waiting) { job in row(job.title, c.owner(job), "查看") { l.inspect(job) } }
            let recent = c.tasks.reversed().filter { $0.status != "submitted" }.prefix(5)
            if !recent.isEmpty {
                HStack {
                    Text("最近任务").font(.system(size: 15, weight: .semibold))
                    Spacer()
                    IconButton("查看全部任务", "arrow.up.right") { l.navigate(.jobs) }
                }.padding(.top, 10)
            }
            if c.tasks.isEmpty {
                HStack(spacing: 18) {
                    Image(systemName: "person.2.badge.plus").font(.system(size: 30)).foregroundStyle(accent)
                    VStack(alignment: .leading, spacing: 6) {
                        Text(c.employees.isEmpty ? "组建你的团队" : "创建第一项任务").font(.title3.bold())
                        Text(c.employees.isEmpty ? "从内置岗位选择员工，也可以自定义职责。" : "为一名员工或整个团队派单。").foregroundStyle(.secondary)
                    }
                    Spacer()
                    if c.employees.isEmpty {
                        IconButton("浏览岗位模板", "person.2") { l.navigate(.staff) }
                    } else {
                        IconButton("创建任务", "plus") { l.navigate(.jobs, Form(action: "assign")) }
                    }
                }.padding(22).pane(22, tint: theme.sample.opacity(0.085))
            }
            ForEach(recent) { job in row(job.title, c.owner(job), job.label) { l.inspect(job) } }
        }
    }

    private func metric(_ page: Page, _ value: Int) -> some View {
        Button { l.navigate(page) } label: {
            VStack(alignment: .leading, spacing: 18) {
                HStack(spacing: 10) {
                    Image(systemName: page.icon).font(.system(size: 16, weight: .semibold))
                        .frame(width: 36, height: 36).foregroundStyle(.white)
                        .brandGlass(15)
                    Text(page.rawValue).font(.system(size: 15, weight: .medium))
                    Spacer()
                    Image(systemName: "arrow.up.right").font(.caption).foregroundStyle(.secondary)
                }
                Text("\(value)").font(.system(size: 38, weight: .semibold, design: .rounded))
                    .monospacedDigit().contentTransition(.numericText())
            }.padding(20).frame(maxWidth: .infinity, alignment: .leading)
        }.buttonStyle(Tile(radius: 24, floating: true, card: true))
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
            .help("查看" + page.rawValue).accessibilityLabel("查看" + page.rawValue + " · " + String(value))
    }

    private var agentIdentity: some View {
        let currentPrefix = AgentNaming.normalized(prefix) ?? AgentNaming.standard
        let name = (l.form.usePrefix ? currentPrefix + "-" : "") + l.form.agentName
        return VStack(alignment: .leading, spacing: 6) {
            input("Agent 名称", $l.form.agentName)
            Toggle("使用前缀（\(currentPrefix)-）", isOn: $l.form.usePrefix).toggleStyle(.switch)
            if let error = l.form.agentNameError {
                Text(error)
            } else if l.form.agentName.isEmpty {
                Text("留空按岗位自动命名，最终名称请查看接入预览。").foregroundStyle(.secondary)
            } else {
                Text("同步后　\(name)").foregroundStyle(.secondary).textSelection(.enabled)
            }
        }
    }

    private var teamMembers: some View {
        let members = l.form.members
        let available = c.employees.filter { !members.contains($0.id) }
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("团队成员 · \(members.count) 人").font(.headline)
                if !members.isEmpty && !members.contains(l.form.lead) {
                    Text("请选择一位负责人").foregroundStyle(.secondary)
                }
                Spacer()
                Button("添加成员", systemImage: "person.badge.plus") {
                    l.filter = ""
                    addingMember = true
                }
                .disabled(available.isEmpty)
                .popover(isPresented: $addingMember) {
                    let candidates = matchingStaff(available)
                    VStack(spacing: 10) {
                        find
                        if candidates.isEmpty {
                            Text("没有匹配的员工").foregroundStyle(.secondary).padding()
                        } else {
                            ScrollView {
                                LazyVStack(spacing: 6) {
                                    ForEach(candidates) { employee in
                                        Button {
                                            if l.form.members.isEmpty { l.form.lead = employee.id }
                                            l.form.members.append(employee.id)
                                            addingMember = false
                                        } label: {
                                            HStack {
                                                rowIdentity(employee.name, employee.role, avatar: employee.avatar)
                                                Image(systemName: "plus").foregroundStyle(accent)
                                            }.padding(10)
                                        }.buttonStyle(Tile()).accessibilityLabel("添加 \(employee.name) · \(employee.role)")
                                    }
                                }
                            }.frame(height: min(320, CGFloat(candidates.count) * 68))
                        }
                    }.padding(16).frame(width: 340)
                }
            }
            if members.isEmpty {
                Text(c.employees.isEmpty ? "请先在员工页聘用员工" : "暂无成员，首位加入的成员将成为负责人。")
                    .foregroundStyle(.secondary)
            }
            ForEach(Array(members.enumerated()), id: \.element) { index, id in
                if let employee = c.employees.first(where: { $0.id == id }) {
                    HStack(spacing: 12) {
                        Text("\(index + 1)").monospacedDigit().foregroundStyle(.secondary)
                        rowIdentity(employee.name, employee.role, avatar: employee.avatar)
                        if l.form.lead == id {
                            Text("负责人").font(.headline).foregroundStyle(accent)
                        } else {
                            Button("设为负责人") { l.form.lead = id }
                                .accessibilityLabel("将\(employee.name)设为负责人")
                        }
                        IconButton("从团队移除\(employee.name)", "minus.circle", .inline) {
                            l.form.members.removeAll { $0 == id }
                            if l.form.lead == id { l.form.lead = "" }
                        }
                    }.padding(.horizontal, 14).padding(.vertical, 10).pane(20)
                }
            }
        }
    }

    @ViewBuilder private var detail: some View {
        switch mode {
        case "company":
            LogoEditor(library: l)
            input("公司名称", $l.form.company)
            input("业务方向", $l.form.direction)
            input("公司目标", $l.form.goal, multiline: true)
            input("公司规则", $l.form.rules, multiline: true)
            Label(l.root ?? "", systemImage: "folder").foregroundStyle(.secondary).textSelection(.enabled)
        case "employee":
            LogoEditor(library: l)
            input("姓名", $l.form.name)
            input("岗位", $l.form.role)
            Text("业务分类").font(.headline)
            HStack {
                ForEach(StaffCategory.allCases, id: \.self) { category in
                    Button(category.label) { l.form.category = category }
                        .buttonStyle(Pill(active: l.form.category == category))
                }
            }
            agentIdentity
            EmployeeModels(form: $l.form)
            input("简介", $l.form.bio)
            input("职责与提示词", $l.form.prompt, multiline: true)
            HStack {
                Text("绑定技能 · \(l.form.skillIds.count)").font(.headline)
                Spacer()
                find.frame(maxWidth: 240)
                refreshSkills
            }
            Text("保存员工时，仅将勾选的本机技能同步到工作区。").foregroundStyle(.secondary)
            skillList(binding: true)
        case "team":
            input("团队名称", $l.form.name)
            input("团队职责", $l.form.duty)
            teamMembers
            Text("协作模式").font(.headline)
            HStack(spacing: 8) {
                ForEach(Cooperation.allCases, id: \.rawValue) { option in
                    Button(option.label) { l.form.mode = option.rawValue }
                        .buttonStyle(Pill(active: l.form.mode == option.rawValue))
                }
            }
            Text((Cooperation(rawValue: l.form.mode)?.hint ?? "") + " 模式仅约定分工，需手动发起。")
                .foregroundStyle(.secondary)
            input("工作流程", $l.form.workflow, multiline: true)
        case "assign":
            input("任务标题", $l.form.title)
            input("任务要求", $l.form.brief, multiline: true)
            Text("执行对象").font(.headline)
            if c.employees.isEmpty { Text("请先前往员工页聘用员工") }
            ForEach(c.teams) { t in target("team", t.id, "团队 · " + t.name) }
            ForEach(c.employees) { e in target("employee", e.id, e.name + " · " + e.role) }
            MemoryReferences(library: l)
            Text("引用已验收经验 · \(l.form.referenceIds.count)").font(.headline).padding(.top, 10)
            let accepted = c.tasks.reversed().filter { $0.status == "accepted" }
            let approved = accepted.filter(recommended) + accepted.filter { !recommended($0) }
            if approved.isEmpty { Text("还没有已验收的任务。").foregroundStyle(.secondary) }
            else { Text("仅将主动选择的经验写入任务指令，派单前请核对敏感内容。").foregroundStyle(.secondary) }
            ForEach(approved) { reference in
                let reason = l.form.targetType == "team" ? "同团队已验收" : "同员工已验收"
                option(reference.title, reference.experience, id: reference.id, selection: $l.form.referenceIds,
                       reason: recommended(reference) ? reason : nil)
            }
        default:
            if let job = current { task(job) }
        }
    }

    private func target(_ type: String, _ id: String, _ name: String) -> some View {
        Button(name) { l.form.targetType = type; l.form.targetId = id }
            .buttonStyle(Pill(active: l.form.targetType == type && l.form.targetId == id))
    }

    private func recommended(_ job: Job) -> Bool {
        !l.form.targetId.isEmpty && job.targetType == l.form.targetType && job.targetId == l.form.targetId
    }

    private func option(_ name: String, _ details: String, id: String, selection: Binding<[String]>, reason: String? = nil) -> some View {
        let selected = selection.wrappedValue.contains(id)
        return VStack(alignment: .leading, spacing: 8) {
            if let reason {
                Label("推荐 · " + reason, systemImage: "sparkles")
                    .font(.callout.weight(.medium)).foregroundStyle(accent)
            }
            Toggle(name, isOn: Binding(get: { selection.wrappedValue.contains(id) }, set: { on in
                var values = selection.wrappedValue.filter { $0 != id }
                if on { values.append(id) }
                selection.wrappedValue = values
            })).toggleStyle(.checkbox).font(.headline)
            Text(details).textSelection(.enabled).foregroundStyle(.secondary)
        }.padding(15).frame(maxWidth: .infinity, alignment: .leading)
            .pane(18, tint: theme.sample.opacity(selected ? 0.14 : 0.035))
    }

    @ViewBuilder private func task(_ job: Job) -> some View {
        Text(job.title).font(.title2.bold())
        Text(c.owner(job) + " · " + job.label).foregroundStyle(job.status == "submitted" ? Color.orange : accent)
        Text(job.brief).textSelection(.enabled)
        if let root = l.root {
            let key = RunKey(root: root, id: job.id)
            TaskSessions(library: l, key: key, job: job).id(key)
        }
        TaskDelivery(library: l, job: job)
        if mode == "submit" {
            input("总成果", $l.form.result, multiline: true)
            Text("请注明提交人、接收人、交接材料和未决事项。").foregroundStyle(.secondary)
        } else {
            Text("提交结果").font(.headline)
            Text(job.result).textSelection(.enabled).padding(16).frame(maxWidth: .infinity, alignment: .leading).modifier(WritingSurface(focused: false, radius: 20))
            if mode == "accept" {
                Button("总结经验", systemImage: "sparkles") { l.summarize(job) }
                    .buttonStyle(Pill()).disabled(l.busy || l.scheduler.active)
                input("经验", $l.form.experience, multiline: true)
                Text("验收后写入 " + job.memoryPath).foregroundStyle(.secondary)
            } else {
                Text("验收经验").font(.headline)
                Text(job.experience).textSelection(.enabled)
            }
        }
    }
}
