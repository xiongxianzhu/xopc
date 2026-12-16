import SwiftUI

struct Office: View {
    @Bindable var l: Library
    @Environment(\.colorScheme) private var scheme
    @FocusState private var focus: String?
    @Environment(\.accessibilityReduceMotion) private var reduced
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
                    CompanyLogo(name: c.company, logo: c.logo, size: 48).padding(.trailing, 5)
                }
                VStack(alignment: .leading, spacing: 5) {
                    if l.page == .home {
                        Text(Date.now.formatted(.dateTime.month().day().weekday().locale(Locale(identifier: "zh_CN"))))
                            .font(.callout.weight(.medium)).foregroundStyle(accent)
                    }
                    Text(l.page == .home ? c.company : l.page.rawValue)
                        .font(.system(size: 27, weight: .bold, design: .rounded)).lineLimit(1)
                }
                Spacer()
                if editing {
                    if l.officeDirty { Text("未保存").foregroundStyle(.secondary) }
                    if mode != "done" {
                        if ["assign", "submit", "accept"].contains(mode) {
                            Button(l.form.submitLabel, action: submit).actionGlass().disabled(l.submittingRun)
                        } else {
                            IconButton(l.form.submitLabel, mode == "employee" && l.form.id.isEmpty ? "person.badge.plus" : "square.and.arrow.down", .primary, action: submit)
                        }
                    }
                } else {
                    IconButton(createTitle, "plus", .primary) {
                        switch l.page {
                        case .staff: l.navigate(.staff, Form(action: "employee"))
                        case .skills: l.navigate(.skills, Form(action: "skill"))
                        case .teams: l.navigate(.teams, Form(action: "team"))
                        default: l.navigate(.jobs, Form(action: "assign"))
                        }
                    }
                }
            }
            if let message = l.notice {
                Label(message, systemImage: "checkmark.circle.fill").foregroundStyle(accent).textSelection(.enabled)
            }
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
        switch l.page { case .staff: "自建员工"; case .skills: "新建技能"; case .teams: "新建团队"; default: "新建任务" }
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
            TextField("搜索", text: $l.filter).textFieldStyle(.plain)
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

    private var activeStaff: [Employee] { matchingStaff(c.employees) }
    private var templates: [Employee] { matchingStaff(c.templates) }

    private func filterLabel(_ category: String) -> String {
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
        HStack {
            ForEach(l.page == .staff ? ["全部","内置","在职"] : l.page == .jobs ? ["全部","待执行","待验收","已验收"] : [], id: \.self) { item in
                Button(filterLabel(item)) { l.category = item }
                    .buttonStyle(Pill(active: item == l.category))
            }
            Spacer()
            find.frame(maxWidth: 220)
        }
    }

    private func matches(_ text: String) -> Bool { l.filter.isEmpty || text.localizedCaseInsensitiveContains(l.filter) }

    private func row(_ title: String, _ caption: String, _ text: String, _ action: @escaping () -> Void) -> some View {
        let icons = ["编辑": "pencil", "查看": "eye", "聘用": "person.badge.plus"]
        let verb = icons[text] == nil ? "查看任务" : text
        return Button(action: action) {
            HStack(spacing: 13) {
                Text(String(title.prefix(1))).font(.headline).foregroundStyle(accent)
                    .frame(width: 38, height: 38).background(accent.opacity(0.11), in: Circle())
                VStack(alignment: .leading, spacing: 5) {
                    Text(title).font(.system(size: 15, weight: .semibold))
                    Text(caption).foregroundStyle(.secondary)
                }.lineLimit(1)
                Spacer()
                if icons[text] == nil { Text(text).foregroundStyle(accent) }
                Image(systemName: icons[text] ?? "chevron.right")
                    .font(.system(size: 15, weight: .medium)).foregroundStyle(accent)
                    .frame(width: 32, height: 32).accessibilityHidden(true)
            }.padding(14)
        }.buttonStyle(Tile(card: true))
            .help(verb + " · " + title)
            .accessibilityLabel([verb, title, caption, icons[text] == nil ? text : ""].joined(separator: " "))
    }

    @ViewBuilder private var overview: some View {
        switch l.page {
        case .skills:
            Text("技能中心").font(.headline)
            Text("技能是派单时附加给员工的指令，不会安装插件或授予权限。").foregroundStyle(.secondary)
            let skills = (c.skills ?? []).filter { matches($0.name + $0.prompt) }
            if skills.isEmpty { Text(l.filter.isEmpty ? "尚未创建技能" : "暂无匹配的技能").foregroundStyle(.secondary) }
            ForEach(skills) { skill in
                row(skill.name, skill.prompt, "编辑") {
                    l.navigate(.skills, Form(action: "skill", id: skill.id, name: skill.name, prompt: skill.prompt))
                }
            }
        case .staff:
            if l.category != "内置" {
                Text("在职员工 · \(activeStaff.count)").font(.headline)
                if activeStaff.isEmpty { Text(l.filter.isEmpty ? "可从内置模板聘用，或自建员工。" : "没有匹配的在职员工").foregroundStyle(.secondary) }
                ForEach(activeStaff) { e in
                    let names = (c.skills ?? []).filter { e.skillIds?.contains($0.id) == true }.map(\.name)
                    row(e.name, ([e.role] + names).joined(separator: " · "), "编辑") { l.navigate(.staff, e.editor) }
                }
            }
            if l.category != "在职" {
                Text("内置模板 · \(templates.count)").font(.headline)
                if templates.isEmpty { Text("没有匹配的内置模板").foregroundStyle(.secondary) }
                ForEach(templates) { e in
                    row(e.name, e.role, "聘用") { l.navigate(.staff, Form(action: "employee", name: e.name, role: e.role, prompt: e.prompt, model: e.model ?? "")) }
                }
            }
        case .teams:
            if c.teams.isEmpty { Text("还没有团队，先加入员工再组队。") }
            ForEach(c.teams.filter { matches($0.name) }) { team in
                row(team.name, "\(team.members.count) 人 · 负责人 " + (c.employees.first { $0.id == team.lead }?.name ?? team.lead), "编辑") {
                    l.navigate(.teams, Form(action: "team", id: team.id, name: team.name, lead: team.lead, members: team.members, duty: team.duty ?? "", mode: team.mode ?? "lead", workflow: team.workflow ?? ""))
                }
            }
        case .jobs:
            let visible = c.tasks.filter { (l.category == "全部" || l.category == $0.label) && matches($0.title + $0.brief) }
            if visible.isEmpty { Text("暂无任务").foregroundStyle(.secondary) }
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
            .help("查看" + page.rawValue).accessibilityLabel("查看" + page.rawValue + " · " + String(value))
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
        case "skill":
            input("技能名称", $l.form.name)
            input("技能指令", $l.form.prompt, multiline: true)
            Text("保存后在员工详情中绑定。修改技能不会改变已有任务。").foregroundStyle(.secondary)
        case "employee":
            input("姓名", $l.form.name)
            input("岗位", $l.form.role)
            input("简介", $l.form.bio)
            input("ChatGPT 模型", $l.form.model)
            Text("留空沿用 ChatGPT 本地执行器默认配置。更改模型只影响后续新派的任务。")
                .font(.callout).foregroundStyle(.secondary)
            input("职责与提示词", $l.form.prompt, multiline: true)
            Text("绑定技能 · \(l.form.skillIds.count)").font(.headline)
            if (c.skills ?? []).isEmpty {
                Text("还没有技能，请先保存员工，再前往技能中心创建。").foregroundStyle(.secondary)
            }
            ForEach(c.skills ?? []) { skill in
                option(skill.name, skill.prompt, id: skill.id, selection: $l.form.skillIds)
            }
        case "team":
            input("团队名称", $l.form.name)
            input("团队职责", $l.form.duty)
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
            Text("已选 \(l.form.members.count) 人 · 请选择一位负责人").font(.headline)
            find
            if c.employees.isEmpty { Text("请先加入员工") }
            ForEach(matchingStaff(c.employees)) { e in
                let order = l.form.members.firstIndex(of: e.id)
                let checked = order != nil
                HStack {
                    if let order { Text("\(order + 1)").monospacedDigit().foregroundStyle(.secondary) }
                    Button(e.name + " · " + e.role, systemImage: checked ? "checkmark.circle.fill" : "circle") {
                        if checked {
                            l.form.members.removeAll { $0 == e.id }
                            if l.form.lead == e.id { l.form.lead = "" }
                        } else {
                            l.form.members.append(e.id)
                            if l.form.lead.isEmpty { l.form.lead = e.id }
                        }
                    }.buttonStyle(Pill(active: checked))
                    Spacer()
                    if checked {
                        Button(l.form.lead == e.id ? "负责人" : "设为负责人") { l.form.lead = e.id }
                            .buttonStyle(Pill(active: l.form.lead == e.id))
                    }
                }
            }
        case "assign":
            input("任务标题", $l.form.title)
            input("任务要求", $l.form.brief, multiline: true)
            Text("执行对象").font(.headline)
            if c.employees.isEmpty { Text("请先前往员工页聘用员工") }
            ForEach(c.teams) { t in target("team", t.id, "团队 · " + t.name) }
            ForEach(c.employees) { e in target("employee", e.id, e.name + " · " + e.role) }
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
        if let root = l.root, job.schedulable {
            let key = RunKey(root: root, id: job.id)
            RunPanel(library: l, key: key, job: job).id(key)
        }
        TaskDelivery(library: l, job: job)
        if mode == "submit" {
            input("总成果", $l.form.result, multiline: true)
            Text("请注明提交人、接收人、交接材料和未决事项。").foregroundStyle(.secondary)
        } else {
            Text("提交结果").font(.headline)
            Text(job.result).textSelection(.enabled).padding(16).frame(maxWidth: .infinity, alignment: .leading).modifier(WritingSurface(focused: false, radius: 20))
            if mode == "accept" {
                input("经验", $l.form.experience, multiline: true)
                Text("验收后写入 20-项目/xopc/经验/\(job.id).md").foregroundStyle(.secondary)
            } else {
                Text("验收经验").font(.headline)
                Text(job.experience).textSelection(.enabled)
            }
        }
    }
}
