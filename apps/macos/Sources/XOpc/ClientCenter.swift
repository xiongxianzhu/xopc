import Foundation
import Observation

struct AIClient: Decodable, Identifiable, Sendable {
    let id, name: String
    let installed, automatic, native, managed: Bool?
    let evidence, path, status, disconnectToken: String?
    var canDisconnect: Bool {
        managed == true && !(disconnectToken ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
}

struct ClientRequest: Encodable, Equatable, Sendable {
    let op = "clients"
    var action: String
    let root, client, project: String
    let writable, native: Bool
    var token = ""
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
    private(set) var message: String?
    private(set) var error: String?
    private var generation = UUID()
    var native = true { didSet { if native != oldValue { invalidate() } } }

    var busy: Bool { working != nil }
    var writing: Bool { working == "apply" || working == "disconnect" }

    func invalidate() {
        guard !writing else { return }
        generation = UUID()
        working = nil
        preview = nil
        error = nil
        message = nil
    }

    func back() {
        guard !writing else { return }
        invalidate()
        selected = nil
    }

    func scan(_ root: String, keeping message: String? = nil) {
        guard !writing else { return }
        invalidate()
        selected = nil
        clients = []
        send(ClientRequest(action: "scan", root: root, client: "", project: "", writable: false, native: false),
             afterScan: message)
    }

    func select(_ client: AIClient) {
        guard !busy else { return }
        invalidate()
        selected = client
        native = client.native == true
    }

    func prepare(root: String, project: String, writable: Bool) {
        guard !busy, let selected, selected.automatic == true, !root.isEmpty else { return }
        send(ClientRequest(action: "preview", root: root, client: selected.id, project: project,
                           writable: writable, native: selected.native == true && native))
    }

    func apply(root: String, project: String, writable: Bool) {
        guard !busy, var request = preview?.request, let selected,
              !request.token.isEmpty, request.client == selected.id, request.root == root,
              request.project == project, request.writable == writable,
              request.native == (selected.native == true && native) else { return }
        request.action = "apply"
        send(request)
    }

    func check(_ client: AIClient, root: String, project: String, writable: Bool) {
        guard !busy, !root.isEmpty else { return }
        send(ClientRequest(action: "check", root: root, client: client.id, project: project,
                           writable: writable, native: false))
    }

    func disconnect(_ client: AIClient, root: String) {
        guard !busy, client.managed == true, !root.isEmpty else { return }
        guard client.canDisconnect, let token = client.disconnectToken,
              clients.contains(where: { $0.id == client.id && $0.canDisconnect && $0.disconnectToken == token }) else {
            error = "断开凭据无效，请重新扫描客户端。"
            return
        }
        send(ClientRequest(action: "disconnect", root: root, client: client.id, project: "",
                           writable: false, native: false, token: token))
    }

    private func send(_ request: ClientRequest, afterScan: String? = nil) {
        let key = UUID()
        generation = key
        working = request.action
        error = nil
        preview = nil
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
                message = afterScan ?? reply.message
            case "preview":
                guard let token = reply.token, !token.isEmpty, let summary = reply.summary, !summary.isEmpty else {
                    error = "预览不完整，请重新生成。"
                    return
                }
                var approved = request
                approved.token = token
                preview = Preview(request: approved, summary: summary)
            case "apply", "disconnect":
                scan(request.root, keeping: reply.message ?? "配置已更新，请重新打开客户端。")
            case "check":
                message = reply.message ?? "本地助手握手完成，请在客户端核实可用性。"
            default: break
            }
        }
    }
}
