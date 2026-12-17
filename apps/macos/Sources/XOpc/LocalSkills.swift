import AppKit
import Observation
import UniformTypeIdentifiers

struct LocalSkill: Decodable, Identifiable, Sendable {
    let id, name, description: String
}

private struct SkillRequest: Encodable, Sendable {
    let op = "skills"
    let action: String
    var path: String?
}

@MainActor @Observable
final class LocalSkills {
    private(set) var items: [LocalSkill] = []
    private(set) var directory: String?
    private(set) var scanning = false
    private(set) var importing = false
    private(set) var error: String?
    private var generation = UUID()

    func refresh() {
        guard !importing else { return }
        scanning = true
        Task { await request(SkillRequest(action: "list")) }
    }

    func chooseImport(in library: Library) {
        guard !scanning, !importing, !library.busy else { return }
        let panel = NSOpenPanel()
        panel.title = "导入技能"
        panel.message = "请选择可信来源的技能目录或 ZIP 压缩包。导入到 ~/.agents/skills，不运行脚本。"
        panel.prompt = "导入"
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowedContentTypes = [.zip, .folder]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        importing = true
        library.busy = true
        Task {
            defer { importing = false; library.busy = false }
            if let names = await request(SkillRequest(action: "import", path: url.path)) {
                library.filter = ""
                library.notice = Toast(names.count == 1 ? "已导入技能 " + names[0] : "已导入 \(names.count) 个技能")
            }
        }
    }

    @discardableResult private func request(_ request: SkillRequest) async -> [String]? {
        let token = UUID()
        generation = token
        scanning = true
        error = nil
        let response = await Task.detached(priority: .userInitiated) { Reply.send(request) }.value
        guard generation == token else { return nil }
        scanning = false
        guard let skills = response.skills, let path = response.directory, path.hasPrefix("/"), response.error == nil else {
            if request.action == "list" { items = [] }
            error = response.error ?? "无法读取本机技能，请刷新重试。"
            return nil
        }
        items = skills
        directory = path
        return response.imported
    }

    func reveal(_ skill: LocalSkill) {
        guard let directory, skill.id.hasPrefix("local:") else { return }
        let folder = String(skill.id.dropFirst("local:".count))
        guard !folder.isEmpty, folder != ".", folder != "..", !folder.contains("/") else { return }
        let file = URL(fileURLWithPath: directory).appendingPathComponent(folder).appendingPathComponent("SKILL.md")
        NSWorkspace.shared.activateFileViewerSelecting([file])
    }
}
