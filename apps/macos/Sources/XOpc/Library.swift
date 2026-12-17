import AppKit
import Observation
import CXOpc
import Darwin

struct Note: Codable, Sendable, Identifiable {
    let path: String
    let content: String
    let project: String
    var id: String { path }
    var title: String { (path as NSString).lastPathComponent.dropLast(3).description }

    func preview(_ term: String) -> String {
        let hit = term.isEmpty ? nil : content.range(of: term, options: .caseInsensitive)?.lowerBound
        let start = hit.map { content.index($0, offsetBy: -12, limitedBy: content.startIndex) ?? content.startIndex } ?? content.startIndex
        let snippet = content[start...].prefix(110).split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return snippet.isEmpty ? "空白笔记" : (start == content.startIndex ? "" : "…") + snippet
    }
}

struct Core: Codable, Sendable {
    var op: String?
    var root: String?
    var notes: [Note]?
    var query: String?
    var project: String?
    var path: String?
    var content: String?
    var original: String?
    var note: Note?
    var error: String?

    func encode(to encoder: Encoder) throws {
        var values = encoder.container(keyedBy: CodingKeys.self)
        try values.encode(op, forKey: .op)
        try values.encodeIfPresent(root, forKey: .root)
        try values.encodeIfPresent(notes, forKey: .notes)
        try values.encodeIfPresent(query, forKey: .query)
        try values.encode(project, forKey: .project)
        try values.encodeIfPresent(path, forKey: .path)
        try values.encodeIfPresent(content, forKey: .content)
        try values.encode(original, forKey: .original)
    }

    func call() -> Core {
        do {
            let request = String(decoding: try JSONEncoder().encode(self), as: UTF8.self)
            guard let result = request.withCString({ xm_call($0) }) else {
                return Core(error: "记忆服务暂时不可用")
            }
            defer { xm_free(result) }
            return try JSONDecoder().decode(Core.self, from: Data(bytes: result, count: strlen(result)))
        } catch {
            return Core(error: "无法读取记忆服务的响应")
        }
    }
}

// Bind background reads to the selected directory, not just its reusable path.
private struct FileSnapshot: Equatable, Sendable {
    let device: dev_t
    let inode: ino_t
    let seconds: Int
    let nanos: Int

    init?(_ path: String, type: mode_t = S_IFDIR) {
        var info = stat()
        guard lstat(path, &info) == 0, (info.st_mode & S_IFMT) == type else { return nil }
        device = info.st_dev
        inode = info.st_ino
        seconds = info.st_mtimespec.tv_sec
        nanos = info.st_mtimespec.tv_nsec
    }

    func matchesRoot(_ path: String) -> Bool {
        guard let now = FileSnapshot(path) else { return false }
        return device == now.device && inode == now.inode
    }
}

@MainActor @Observable
final class Library {
    let scheduler = Scheduler()
    let localSkills = LocalSkills()
    var company = Company()
    var form = Form()
    var baseline = Form()
    var deliveries: [String: String] = [:]
    var officeDirty: Bool { form != baseline || !deliveries.isEmpty }
    var page = Page.home
    var filter = ""
    var category = "全部"
    var staffCategory: StaffCategory?
    var notice: Toast?
    var running = false
    var root: String?
    var notes: [Note] = []
    var counts: [String: Int] = [:]
    var results: [Note] = []
    var project: String? { didSet { search() } }
    var query = "" { didSet { search() } }
    var selected: Note?
    var creating = false
    var draft = ""
    var filename = ""
    var busy = false
    var warning: String?
    var revision = UUID()
    var dirty: Bool { creating ? !filename.isEmpty || !draft.isEmpty : !draft.utf8.elementsEqual((selected?.content ?? "").utf8) }
    private var pending: Task<Void, Never>?
    private var rootSnapshot: FileSnapshot?
    private var inboxSnapshot: FileSnapshot?
    private var workspaceToken = UUID()
    private var scanningInbox = false
    private var companySnapshot: FileSnapshot?
    private var checkingCompany = false

    func refreshCompanyIfChanged() {
        guard !checkingCompany, !busy, !officeDirty, form.action.isEmpty,
              page == .home || page == .jobs, let folder = root, let identity = rootSnapshot else { return }
        let token = workspaceToken, version = company.version
        let file = URL(fileURLWithPath: folder).appendingPathComponent(".xopc/company.json").path
        guard identity.matchesRoot(folder), let stamp = FileSnapshot(file, type: S_IFREG), stamp != companySnapshot else { return }
        checkingCompany = true
        Task {
            defer { checkingCompany = false }
            let reply = await Task.detached(priority: .utility) { Reply.send(Form(action: "load", root: folder)) }.value
            guard !busy, !officeDirty, form.action.isEmpty, page == .home || page == .jobs,
                  token == workspaceToken, version == company.version, identity.matchesRoot(folder),
                  stamp == FileSnapshot(file, type: S_IFREG) else { return }
            guard let state = reply.state else { warning = reply.error ?? "刷新任务失败"; return }
            companySnapshot = stamp
            if state.version != version { company = state }
        }
    }

    func checkInbox() {
        guard !busy, !scanningInbox, let folder = root, let identity = rootSnapshot else { return }
        scanningInbox = true
        let token = workspaceToken
        let previous = inboxSnapshot
        Task {
            let change = await Task.detached(priority: .utility) { () -> (FileSnapshot, [Note])? in
                guard identity.matchesRoot(folder) else { return nil }
                let inbox = URL(fileURLWithPath: folder).appendingPathComponent("00-收件箱").path
                guard let current = FileSnapshot(inbox), current != previous,
                      let incoming = Core(op: "inbox", root: folder).call().notes,
                      current == FileSnapshot(inbox), identity.matchesRoot(folder) else { return nil }
                return (current, incoming)
            }.value
            scanningInbox = false
            guard !busy, workspaceToken == token, root == folder, let (stamp, incoming) = change else { return }
            inboxSnapshot = stamp
            guard !incoming.isEmpty else { return }
            var paths = Set(notes.map(\.path))
            let additions = incoming.filter {
                $0.project == "00-收件箱" && $0.path.hasPrefix("00-收件箱/") && paths.insert($0.path).inserted
            }
            guard !additions.isEmpty else { return }
            update((notes + additions).sorted { $0.path < $1.path })
            search()
        }
    }

    func choose() {
        guard !busy else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.prompt = "打开公司工作区"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        load(url.path)
    }

    private static let lastWorkspaceKey = "xopc.lastWorkspace"

    func restoreWorkspace() {
        guard let folder = UserDefaults.standard.string(forKey: Self.lastWorkspaceKey),
              folder.hasPrefix("/") else { return }
        load(folder, restoring: true)
    }

    func load(_ folder: String, restoring: Bool = false, memoryOnly: Bool = false) {
        if scheduler.active { warning = "请先结束当前公司的调度，再重新加载或切换目录。"; return }
        guard canLeave() else { return }
        busy = true
        let initialDraft = draft, initialName = filename
        let previous = root == folder ? selected?.path : nil
        Task {
            let (identity, response) = await Task.detached {
                let snapshot = FileSnapshot(folder)
                if restoring && snapshot == nil {
                    return (snapshot, Core(error: "上次的工作区不可用，请重新选择文件夹。"))
                }
                return (snapshot, Core(op: "load", root: folder).call())
            }.value
            busy = false
            guard draft.utf8.elementsEqual(initialDraft.utf8),
                  filename.utf8.elementsEqual(initialName.utf8) else {
                warning = "读取期间草稿有变化，已保留当前编辑内容。"
                return
            }
            guard let items = response.notes else {
                if restoring { UserDefaults.standard.removeObject(forKey: Self.lastWorkspaceKey) }
                warning = response.error ?? "无法读取此文件夹，请检查访问权限"
                return
            }
            if memoryOnly {
                update(items)
                if let project, counts[project] == nil { self.project = nil }
                else { search() }
                display(items.first { $0.path == previous } ?? items.first { project == nil || $0.project == project })
                notice = Toast("已刷新记忆")
                return
            }
            let reply = Reply.send(Form(action: "load", root: folder))
            guard let state = reply.state else {
                if restoring { UserDefaults.standard.removeObject(forKey: Self.lastWorkspaceKey) }
                warning = reply.error ?? "无法读取公司"
                return
            }
            scheduler.clearInactive()
            company = state
            show(state.version == 0 ? .company : .home, state.version == 0 ? state.editor : Form())
            companySnapshot = nil
            rootSnapshot = identity
            inboxSnapshot = nil
            workspaceToken = UUID()
            root = folder
            UserDefaults.standard.set(folder, forKey: Self.lastWorkspaceKey)
            update(items)
            project = nil
            query = ""
            display(items.first { $0.path == previous } ?? items.first)
        }
    }

    func update(_ items: [Note]) {
        notes = items
        counts = items.reduce(into: [:]) { $0[$1.project, default: 0] += 1 }
    }

    func search() {
        pending?.cancel()
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !term.isEmpty || project != nil else { results = notes; return }
        let request = Core(op: "search", notes: notes, query: term, project: project)
        pending = Task {
            try? await Task.sleep(for: .milliseconds(140))
            guard !Task.isCancelled else { return }
            let response = await Task.detached { request.call() }.value
            guard !Task.isCancelled else { return }
            if let items = response.notes { results = items }
            else { warning = response.error ?? "检索失败" }
        }
    }

    func open(_ note: Note) {
        guard note.path != selected?.path, canLeave() else { return }
        // A debounced search may still be displaying the snapshot before the last save.
        guard let latest = notes.first(where: { $0.path == note.path }) else { return }
        display(latest)
    }

    func display(_ note: Note?) {
        revision = UUID()
        selected = note
        creating = false
        filename = ""
        draft = note?.content ?? ""
        warning = nil
    }

    func newNote() {
        guard root != nil, canLeave() else { return }
        show(.memory)
        display(nil)
        creating = true
    }

    func canLeave() -> Bool {
        guard !busy else { return false }
        if page != .memory {
            guard officeDirty else { return true }
            return confirm("放弃未保存的修改？", "请先复制或保存内容，再离开当前页面。", "放弃修改")
        }
        guard dirty else { return true }
        let alert = NSAlert()
        alert.messageText = "要保存对这篇记忆的修改吗？"
        alert.informativeText = "放弃修改后将无法恢复当前草稿。"
        alert.addButton(withTitle: "保存")
        alert.addButton(withTitle: "取消").keyEquivalent = "\u{1b}"
        alert.addButton(withTitle: "放弃修改").hasDestructiveAction = true
        switch alert.runModal() {
        case .alertFirstButtonReturn: return save()
        case .alertThirdButtonReturn: return true
        default: return false
        }
    }

    @discardableResult
    func save() -> Bool {
        guard !busy, let root, creating || selected != nil else { return false }
        let name = filename.trimmingCharacters(in: .whitespacesAndNewlines)
        if creating && (name.isEmpty || name.hasSuffix("/")) {
            warning = "请输入文件名"
            return false
        }
        let path = selected?.path ?? (name.lowercased().hasSuffix(".md") ? name : name + ".md")
        let result = Core(op: "save", root: root, path: path, content: draft, original: selected?.content).call()
        guard let saved = result.note else {
            warning = result.error ?? "保存失败，草稿已保留"
            return false
        }
        if creating {
            update((notes + [saved]).sorted { $0.path < $1.path })
            project = nil
            query = ""
            display(saved)
        } else {
            notes = notes.map { $0.path == saved.path ? saved : $0 }
            selected = saved
            warning = nil
            search()
        }
        return true
    }
}
