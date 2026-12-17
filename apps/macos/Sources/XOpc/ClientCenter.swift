import Foundation
import Observation

enum DelegationMode: String, Codable, CaseIterable, Sendable {
    case manual, smart, preferred, full

    var label: String {
        switch self {
        case .manual: "手动委派"
        case .smart: "智能委派"
        case .preferred: "优先委派"
        case .full: "全面委派"
        }
    }

    var hint: String {
        switch self {
        case .manual: "仅在你点名员工或岗位时委派。"
        case .smart: "由主会话判断是否需要员工协作。"
        case .preferred: "专业任务有匹配岗位时，优先交给员工。"
        case .full: "除闲聊和基础问答外，所有执行任务都优先交给员工。"
        }
    }
}

struct AIClient: Decodable, Identifiable, Sendable {
    let id, name: String
    let installed, automatic, native, managed, autoDelegate: Bool?
    let delegationMode: DelegationMode?
    let recordDelegation, editable: Bool?
    let project: String?
    var delegationFile: String? {
        guard native == true else { return nil }
        switch id {
        case "codex": return "AGENTS.md"
        case "claude": return "CLAUDE.md"
        case "gemini": return "GEMINI.md"
        default: return nil
        }
    }
    let evidence, path, status, disconnectToken: String?
    var canDisconnect: Bool {
        managed == true && !(disconnectToken ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
}

enum AgentNaming {
    static let key = "xopc.rolePrefix"
    static let standard = "xopc"

    static func valid(_ value: String, limit: Int) -> Bool {
        (1...limit).contains(value.utf8.count) &&
            value.range(of: #"\A[a-z0-9]+(?:-[a-z0-9]+)*\z"#, options: .regularExpression) != nil
    }

    static func normalized(_ input: String) -> String? {
        let value = input.hasSuffix("-") ? String(input.dropLast()) : input
        return valid(value, limit: 20) ? value : nil
    }

    static var current: String {
        UserDefaults.standard.string(forKey: key).flatMap(normalized) ?? standard
    }
}

struct ClientRequest: Encodable, Equatable, Sendable {
    let op = "clients"
    var action: String
    let root, client, project: String
    let writable = false
    let native: Bool
    var editable = false
    var token = ""
    var rolePrefix: String?
    var autoDelegate: Bool?
    var delegationMode: DelegationMode?
    var recordDelegation: Bool?
}

@MainActor @Observable
final class ClientCenter {
    struct Preview {
        let request: ClientRequest
        let summary: String
    }

    private(set) var clients: [AIClient] = []
    private(set) var working: String?
    private(set) var selected: AIClient?
    private(set) var preview: Preview?
    var notice: Toast?
    private(set) var message: String?
    private(set) var error: String?
    private var generation = UUID()
    var native = true { didSet { if native != oldValue { invalidate() } } }
    var delegationMode: DelegationMode = .preferred {
        didSet { if delegationMode != oldValue { invalidate() } }
    }
    var recordDelegation = false {
        didSet { if recordDelegation != oldValue { invalidate() } }
    }
    var supportsRecording: Bool {
        guard let selected, let activeMode, activeMode != .manual else { return false }
        return selected.id == "codex" || selected.id == "claude"
    }
    private var activeMode: DelegationMode? {
        native && selected?.delegationFile != nil ? delegationMode : nil
    }

    var busy: Bool { working != nil }
    var writing: Bool { working == "apply" || working == "disconnect" }

    func invalidate() {
        guard !writing else { return }
        generation = UUID()
        working = nil
        preview = nil
        error = nil
        notice = nil
        message = nil
    }

    func back() {
        guard !writing else { return }
        invalidate()
        selected = nil
    }

    func scan(_ root: String) {
        guard !writing else { return }
        invalidate()
        selected = nil
        clients = []
        send(ClientRequest(action: "scan", root: root, client: "", project: "", native: false))
    }

    func select(_ client: AIClient) {
        guard !busy else { return }
        invalidate()
        selected = client
        native = client.native == true
        recordDelegation = client.recordDelegation == true
        delegationMode = client.delegationMode ?? (client.managed == true ? (client.autoDelegate == true ? .smart : .manual) : .preferred)
    }

    func prepare(root: String, project: String, editable: Bool = false) {
        guard !busy, let selected, selected.automatic == true, !root.isEmpty else { return }
        send(ClientRequest(action: "preview", root: root, client: selected.id, project: project,
                           native: selected.native == true && native,
                           editable: editable, rolePrefix: AgentNaming.current,
                           autoDelegate: activeMode != nil && activeMode != .manual, delegationMode: activeMode,
                           recordDelegation: supportsRecording && recordDelegation))
    }

    func apply(root: String, project: String, editable: Bool = false) {
        guard !busy, var request = preview?.request, let selected,
              !request.token.isEmpty, request.client == selected.id, request.root == root,
              request.project == project, request.editable == editable,
              request.native == (selected.native == true && native),
              request.delegationMode == activeMode,
              request.recordDelegation == (supportsRecording && recordDelegation) else { return }
        request.action = "apply"
        send(request)
    }

    func check(_ client: AIClient, root: String, project: String, editable: Bool = false) {
        guard !busy, !root.isEmpty else { return }
        send(ClientRequest(action: "check", root: root, client: client.id, project: project,
                           native: false, editable: editable, recordDelegation: client.recordDelegation == true))
    }

    func disconnect(_ client: AIClient, root: String) {
        guard !busy, client.managed == true, !root.isEmpty else { return }
        guard client.canDisconnect, let token = client.disconnectToken,
              clients.contains(where: { $0.id == client.id && $0.canDisconnect && $0.disconnectToken == token }) else {
            error = "断开凭据无效，请重新扫描客户端。"
            return
        }
        send(ClientRequest(action: "disconnect", root: root, client: client.id, project: "",
                           native: false, token: token))
    }

    private func send(_ request: ClientRequest) {
        let key = UUID()
        generation = key
        working = request.action
        error = nil
        preview = nil
        notice = nil
        message = nil
        Task {
            let reply = await Task.detached { Reply.send(request) }.value
            guard generation == key else { return }
            working = nil
            if let problem = reply.error { error = problem; return }
            switch request.action {
            case "scan":
                guard let list = reply.clients else { error = "无法读取客户端列表。可使用手动配置。"; return }
                clients = list.filter { $0.installed == true } + list.filter { $0.installed != true }
                message = reply.message
            case "preview":
                guard let token = reply.token, !token.isEmpty, let summary = reply.summary, !summary.isEmpty else {
                    error = "预览不完整，请重新生成。"
                    return
                }
                var approved = request
                approved.token = token
                preview = Preview(request: approved, summary: summary)
            case "apply", "disconnect":
                scan(request.root)
                notice = Toast(reply.message ?? "配置已更新，请重新打开客户端。")
            case "check":
                notice = Toast(reply.message ?? "本地助手握手完成，请在客户端核实可用性。")
            default: break
            }
        }
    }
}
