import AppKit
import CXOpc

enum Page: String, CaseIterable {
    case home = "工作台", staff = "员工", skills = "技能", teams = "团队", jobs = "任务", memory = "记忆", company = "公司资料"
    var icon: String {
        switch self {
        case .home: "square.grid.2x2"
        case .staff: "person.crop.circle"
        case .skills: "wand.and.stars"
        case .teams: "person.3"
        case .jobs: "checklist"
        case .memory: "books.vertical"
        case .company: "building.2"
        }
    }
}

struct Skill: Codable, Identifiable {
    let id, name, prompt: String
}

enum Cooperation: String, CaseIterable {
    case lead, sequence, parallel, review, custom
    var label: String {
        switch self {
        case .lead: "负责人统筹"
        case .sequence: "顺序交接"
        case .parallel: "并行分工"
        case .review: "复核"
        case .custom: "自定义"
        }
    }
    var hint: String {
        switch self {
        case .lead: "由负责人安排分工并汇总交付。"
        case .sequence: "按加入团队的顺序依次交接成果。"
        case .parallel: "各成员独立工作，由负责人整合结果。"
        case .review: "明确产出与复核岗位，核对后汇总。"
        case .custom: "在工作流程中指定每一步的岗位、产物和交接对象。"
        }
    }
}

enum StaffCategory: String, Codable, CaseIterable {
    case xdev, xdrama, general

    var label: String {
        switch self {
        case .xdev: "软件研发"
        case .xdrama: "AI 漫剧"
        case .general: "公司通用"
        }
    }
}

struct Employee: Codable, Identifiable {
    let category: StaffCategory?
    let bio, model, agentName, avatar: String?
    let toolModels: [String: String]?
    let usePrefix: Bool?
    let skillIds: [String]?
    var editor: Form {
        Form(action: "employee", id: id, name: name, role: role, prompt: prompt, avatar: avatar ?? "", bio: bio ?? "",
             skillIds: skillIds ?? [], model: model ?? "", toolModels: toolModels?.filter { !$0.value.isEmpty } ?? [:],
             agentName: agentName ?? "", usePrefix: usePrefix ?? true,
             category: category ?? .general)
    }
    var hiringDraft: Form {
        var draft = editor
        draft.id = ""
        return draft
    }
    let id, name, role, prompt: String
}
struct Team: Codable, Identifiable, Equatable {
    let id, name, lead: String
    let members: [String]
    let duty, mode, workflow: String?

    var editor: Form {
        Form(action: "team", id: id, name: name, lead: lead, members: members,
             duty: duty ?? "", mode: mode ?? "lead", workflow: workflow ?? "", baselineTeam: self)
    }
}
struct Job: Codable, Identifiable {
    struct Handoff: Codable {
        let name, instructions: String
        let employeeId, result, model: String?
    }
    let mode, lead: String?
    let handoffs: [Handoff]?
    let referenceIds: [String]?
    let experiencePath, deliverySource: String?
    var memoryPath: String { experiencePath ?? "20-项目/xopc/经验/\(id).md" }
    let id, title, brief, targetType, targetId, instructions, status, result, experience: String
    var label: String { status == "accepted" ? "已验收" : status == "submitted" ? "待验收" : "待执行" }
}
struct Company: Codable {
    var company = ""
    var logo = ""
    var direction, goal, rules: String?
    var skills: [Skill]?
    var editor: Form {
        Form(action: "company", company: company, logo: logo, direction: direction ?? "", goal: goal ?? "", rules: rules ?? "")
    }
    var version = 0
    var templates: [Employee] = []
    var employees: [Employee] = []
    var dismissedEmployees: [String: String]?
    var teams: [Team] = []
    var tasks: [Job] = []
    func owner(_ job: Job) -> String {
        if let source = job.deliverySource { return source + " · " + (job.handoffs ?? []).map(\.name).joined(separator: "、") }
        if job.targetType == "team" { return teams.first { $0.id == job.targetId }?.name ?? job.targetId }
        return employees.first { $0.id == job.targetId }?.name
            ?? job.handoffs?.first { $0.employeeId == job.targetId }?.name
            ?? dismissedEmployees?[job.targetId]
            ?? job.handoffs?.first?.name ?? job.targetId
    }
}
struct Form: Codable, Equatable {
    var op = "opc", action = "", root = "", version = 0
    var id = "", name = "", role = "", prompt = "", lead = "", members: [String] = []
    var title = "", brief = "", targetType = "employee", targetId = "", result = "", experience = "", company = ""
    var logo = "", avatar = ""
    var direction = "", goal = "", rules = "", bio = ""
    var skillIds: [String] = []
    var localSkillIds: [String]?
    var duty = "", mode = "lead", workflow = ""
    var referenceIds: [String] = []
    var memoryPaths: [String] = []
    var employeeId = ""
    var model = ""
    var toolModels: [String: String] = [:]
    var agentName = ""
    var usePrefix = true
    var category = StaffCategory.general
    var templateIds: [String]?
    var baselineTeam: Team?
    var ephemeral: Bool?

    var agentNameError: String? {
        guard action == "employee", !agentName.isEmpty, !AgentNaming.valid(agentName, limit: 40) else { return nil }
        return "Agent 名称限 1–40 位小写字母或数字，组间可用单个连字符。"
    }

    var submitLabel: String {
        switch action {
        case "employee": id.isEmpty ? "加入公司" : "保存员工"
        case "team": "保存团队"
        case "assign": "派单"
        case "submit": "提交结果"
        case "accept": "验收并写入记忆"
        default: "保存公司"
        }
    }
    var missing: String? {
        let required: [(String,String)]
        switch action {
        case "employee": required = [(name,"姓名"),(role,"岗位"),(prompt,"职责与提示词")]
        case "team": required = [(name,"团队名称"),(lead,"负责人")]
        case "assign": required = [(title,"任务标题"),(brief,"任务要求"),(targetId,"执行对象")]
        case "submit": required = [(result,"总成果")]
        case "accept": required = [(experience,"经验")]
        default: required = [(company,"公司名称")]
        }
        return required.first { $0.0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }?.1
    }
}

struct Reply: Decodable {
    var clients: [AIClient]?
    var skills: [LocalSkill]?
    var imported: [String]?
    var directory: String?
    var message, token, summary: String?
    var initialized: Bool?
    var branch, remote: String?
    var files: [String]?
    var ahead, behind: Int?
    var run: RunSnapshot?
    var history: [RunSnapshot]?
    var sessions: [TaskSession]?
    var sessionError, threadId: String?
    var sessionWarning: String? {
        guard let sessionError else { return nil }
        let command = threadId.flatMap { UUID(uuidString: $0) }.map { "  codex resume -C . " + $0.uuidString.lowercased() } ?? ""
        return "已保留草稿。会话关联失败：" + sessionError + command
    }
    var state: Company?
    var result: String?
    var error: String?
    static func send(_ request: some Encodable) -> Reply {
        do {
            let json = String(decoding: try JSONEncoder().encode(request), as: UTF8.self)
            guard let ptr = json.withCString({ xm_call($0) }) else { return Reply(error: "服务不可用") }
            defer { xm_free(ptr) }
            return try JSONDecoder().decode(Self.self, from: Data(bytes: ptr, count: strlen(ptr)))
        } catch { return Reply(error: "公司数据格式错误") }
    }
}

extension Library {
    func navigate(_ destination: Page, _ input: Form = Form()) {
        guard canLeave() else { return }
        if page == .memory && dirty { display(selected) }
        show(destination, input)
        refreshCompanyIfChanged()
    }

    func show(_ destination: Page, _ input: Form = Form()) {
        deliveries.removeAll()
        scheduler.clearInactive()
        if destination == .jobs, let root, company.tasks.contains(where: { $0.id == input.id && $0.schedulable }) {
            scheduler.refresh(RunKey(root: root, id: input.id))
        }
        page = destination
        form = input
        baseline = input
        notice = nil
        warning = nil
        filter = ""
        category = "全部"
        staffCategory = nil
        if destination == .skills || input.action == "employee" { localSkills.refresh() }
    }

    func inspect(_ job: Job) {
        navigate(.jobs, Form(action: job.status == "assigned" ? "submit" : job.status == "submitted" ? "accept" : "done", id: job.id))
    }

    func confirm(_ message: String, _ detail: String, _ button: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        alert.addButton(withTitle: "取消").keyEquivalent = "\u{1b}"
        alert.addButton(withTitle: button)
        return alert.runModal() == .alertSecondButtonReturn
    }

    func hire(_ template: Employee) {
        updateStaff(template.hiringDraft, notice: "已聘用 \(template.name) · \(template.role)")
    }

    func hireTemplates(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        updateStaff(Form(action: "hireTemplates", templateIds: ids))
    }

    func dismissEmployee(_ employee: Employee) {
        guard confirm("解雇 \(employee.name)（\(employee.role)）？",
                      "该员工将离开在职列表，历史任务记录保留。", "解雇") else { return }
        updateStaff(Form(action: "dismiss", id: employee.id), notice: "已解雇 \(employee.name) · \(employee.role)")
    }

    private func updateStaff(_ draft: Form, notice message: String? = nil) {
        guard !busy, let root, page == .staff, form.action.isEmpty else { return }
        var request = draft
        request.root = root
        request.version = company.version
        let reply = Reply.send(request)
        notice = nil
        guard let next = reply.state else { warning = reply.error ?? "员工变更失败"; return }
        let added = next.employees.count - company.employees.count
        company = next
        warning = nil
        notice = Toast(message ?? "已新增 \(added) 名员工")
    }

    @discardableResult func commit() -> Bool {
        guard !busy, let root, !["","done"].contains(form.action) else { return false }
        if submittingRun { warning = "请等待运行结束再提交。"; return false }
        if form.action == "submit", !deliveries.isEmpty {
            warning = "仍有未保存的个人成果，请逐一保存或还原后再提交。"
            return false
        }
        if let field = form.missing { warning = "请填写或选择" + field; return false }
        if let error = form.agentNameError { warning = error; return false }
        let path = company.tasks.first { $0.id == form.id }?.memoryPath ?? "20-项目/xopc/经验/\(form.id).md"
        if form.action == "accept" && !confirm("确认验收并写入记忆？", path, "确认验收") { return false }
        var request = form
        if request.action == "employee" {
            if let error = request.employeeModelError { warning = error; return false }
            guard !localSkills.scanning else { warning = "请等本机技能刷新完成再保存。"; return false }
            let available = Set(localSkills.items.map(\.id))
            guard request.skillIds.allSatisfy({ baseline.skillIds.contains($0) || available.contains($0) }) else {
                warning = "新勾选的技能已不可用，请刷新或取消勾选。"
                return false
            }
            request.localSkillIds = request.skillIds.filter(available.contains)
        }
        request.root = root
        request.version = company.version
        let reply = Reply.send(request)
        guard let next = reply.state else { warning = reply.error ?? "保存失败"; return false }
        let old = company
        company = next
        switch request.action {
        case "assign", "submit", "accept":
            let job = next.tasks.first { item in
                request.action == "assign" ? !old.tasks.contains { $0.id == item.id } : item.id == request.id
            }
            if let job { show(.jobs, Form(action: job.status == "assigned" ? "submit" : job.status == "submitted" ? "accept" : "done", id: job.id)) }
            else { show(.jobs) }
            if request.action == "accept" {
                let path = job?.memoryPath ?? path
                let memory = Core(op: "load", root: root).call()
                if let items = memory.notes {
                    update(items)
                    project = nil
                    query = ""
                    display(items.first { $0.path == path })
                } else { warning = memory.error ?? "记忆刷新失败" }
                notice = Toast("已写入 " + path)
            }
        case "company": show(.home)
        case "employee":
            let employee = next.employees.first { item in
                request.id.isEmpty ? !old.employees.contains { $0.id == item.id } : item.id == request.id
            }
            if let e = employee { show(.staff, e.editor) }
            else { show(.staff) }
            notice = Toast("员工已保存")
        default: show(page); notice = Toast("团队已保存")
        }
        return true
    }

    func deliver(_ handoff: Job.Handoff) {
        guard !busy, let root, form.action == "submit",
              let id = handoff.employeeId, !id.isEmpty, let text = deliveries[id] else { return }
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            warning = "请填写" + handoff.name + "的成果"
            return
        }
        let request = Form(action: "deliver", root: root, version: company.version, id: form.id,
                           result: text, employeeId: id)
        let reply = Reply.send(request)
        guard let next = reply.state else { warning = reply.error ?? "保存失败"; return }
        company = next
        deliveries[id] = nil
        warning = nil
        notice = Toast(handoff.name + "的个人成果已保存")
    }

    func merge(_ job: Job) {
        guard !busy, form.id == job.id, form.action == "submit" else { return }
        guard deliveries.isEmpty else { warning = "请先保存个人成果，再汇总。"; return }
        let sections = (job.handoffs ?? []).compactMap { h -> String? in
            guard let result = h.result, !result.isEmpty else { return nil }
            return "### " + h.name + "\n" + result
        }
        guard !sections.isEmpty else { warning = "暂时没有已保存的个人成果"; return }
        let merged = sections.joined(separator: "\n\n")
        if !form.result.hasSuffix(merged) {
            form.result += (form.result.isEmpty ? "" : "\n\n") + merged
        }
        warning = nil
        notice = Toast("已汇总 \(sections.count) 份已保存成果，请核对总成果。")
    }

    func dispatch(_ job: Job, member: Job.Handoff? = nil) {
        guard !busy, let root, form.id == job.id, job.status == "assigned" else { return }
        let id = member?.employeeId
        if member != nil && (id ?? "").isEmpty { return }
        let scope = member.map { "仅发送「" + $0.name + "」的岗位指令" } ?? "发送整单指令"
        let model = member?.model ?? ""
        let modelName = model.isEmpty ? "ChatGPT 本地执行器默认配置" : model
        let ephemeral = SessionPolicy.ephemeral
        guard confirm("交给 ChatGPT 执行？", "模型 · " + modelName + "\n" + scope + "，可能包含公司信息、技能和经验。请核对敏感内容。已登录的 ChatGPT 可能消耗额度，即使在只读环境中仍可能读取本机资料。返回内容追加到对应草稿，请手动核对保存。\n" + SessionPolicy.notice(ephemeral), "交给 ChatGPT") else { return }
        let request = Execution(root: root, id: job.id, employeeId: id, ephemeral: ephemeral,
                                single: member != nil, instructions: member?.instructions ?? job.instructions, model: model)
        busy = true
        running = true
        warning = nil
        notice = nil
        Task {
            let reply = await Task.detached { Reply.send(request) }.value
            running = false
            busy = false
            guard form.id == job.id, let result = reply.result else {
                warning = reply.error ?? "ChatGPT 未返回成果"
                return
            }
            if let id {
                let existing = deliveries[id] ?? member?.result ?? ""
                deliveries[id] = existing.isEmpty ? result : existing + "\n\n" + result
            } else {
                form.result += (form.result.isEmpty ? "" : "\n\n") + result
            }
            if let issue = reply.sessionWarning { warning = issue }
            else { notice = Toast("ChatGPT 已返回，请核对后手动保存") }
        }
    }
}

private struct Execution: Encodable, Sendable {
    let op = "dispatch"
    let root, id: String
    let employeeId: String?
    let ephemeral: Bool
    let single: Bool
    let instructions: String
    let model: String
}
