import SwiftUI

enum SessionPolicy {
    static let key = "xopc.ephemeral"
    static var ephemeral: Bool { UserDefaults.standard.bool(forKey: key) }

    static func notice(_ ephemeral: Bool) -> String {
        ephemeral ? "本次使用临时会话，无法续聊。已保存的会话、任务成果和运行归档不受影响。"
                  : "ChatGPT 会在本机保留对话，xopc 在工作区记录会话关联。可在任务详情继续交谈。"
    }
}

struct TaskSession: Decodable, Identifiable, Sendable {
    let threadId, title, employeeId, kind: String
    var id: String { threadId }
}

struct SessionActions: View {
    let library: Library
    let session: TaskSession

    var body: some View {
        if let uuid = UUID(uuidString: session.threadId) {
            let id = uuid.uuidString.lowercased()
            IconButton("复制续聊命令", "doc.on.doc", .inline) {
                NSPasteboard.general.clearContents()
                if NSPasteboard.general.setString("codex resume -C . " + id, forType: .string) {
                    library.notice = Toast("已复制续聊命令，请在可信目录下运行")
                } else { library.warning = "未能复制续聊命令。" }
            }
            IconButton("在 ChatGPT 中继续交谈", "arrow.up.right.square", .inline) {
                guard let url = URL(string: "codex://threads/" + id), NSWorkspace.shared.open(url) else {
                    library.warning = "无法打开 ChatGPT，请复制续聊命令并在终端运行。"
                    return
                }
            }
        }
    }
}

struct TaskSessions: View {
    private struct Request: Encodable, Sendable {
        let op = "sessions"
        let root, id: String
    }
    let library: Library
    let key: RunKey
    let job: Job
    @LocalState private var sessions: [TaskSession] = []
    @LocalState private var expanded = false
    @LocalState private var error: String?
    @LocalState private var revision = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button("关联会话 · \(sessions.count)", systemImage: expanded ? "chevron.down" : "chevron.right") {
                    expanded.toggle()
                }
                Spacer()
                IconButton("刷新关联会话", "arrow.clockwise", .inline) { revision = UUID() }
            }
            if let error {
                Text(error).foregroundStyle(.secondary).textSelection(.enabled)
            } else if expanded {
                if sessions.isEmpty {
                    Text("暂无关联会话。使用非临时会话执行任务或总结经验后可在这里查看。").foregroundStyle(.secondary)
                } else {
                    Text("最新会话在前。续聊内容不会自动写回任务，重新执行会创建新会话。")
                        .font(.callout).foregroundStyle(.secondary)
                    ForEach(sessions) { session in
                        HStack {
                            Text(session.title).lineLimit(1).truncationMode(.middle).help(session.title)
                            Spacer()
                            Text(session.threadId.suffix(8)).font(.caption.monospaced()).foregroundStyle(.secondary)
                            SessionActions(library: library, session: session)
                        }
                    }
                }
            }
        }
        .onChange(of: library.running) { if !library.running { revision = UUID() } }
        .onChange(of: library.scheduler[key].run?.workers.map(\.threadId)) { revision = UUID() }
        .onChange(of: library.scheduler[key].run?.active) { revision = UUID() }
        .task(id: revision) {
            let request = Request(root: key.root, id: key.id)
            let reply = await Task.detached(priority: .utility) { Reply.send(request) }.value
            guard !Task.isCancelled else { return }
            sessions = reply.sessions ?? []
            error = reply.error
        }
        if job.schedulable {
            RunPanel(library: library, key: key, job: job, sessions: sessions)
        }
    }
}
