import AppKit
import Observation

struct RunKey: Hashable, Sendable {
    let root: String
    let id: String
}

struct RunSnapshot: Decodable, Sendable {
    struct Worker: Decodable, Sendable, Identifiable {
        let employeeId, name, status, result, error, threadId: String
        let attempt, pid: Int
        let model: String?
        let inputTokens, outputTokens, cachedInputTokens: UInt64?
        var id: String { employeeId }
    }
    struct Event: Decodable, Sendable, Identifiable {
        let seq, at: Int
        let employeeId, message: String
        var id: Int { seq }
    }
    let runId, taskId, mode, status: String
    let workers: [Worker]
    let finishedAt: Int?
    let archiveError: String?
    let events: [Event]
    var active: Bool { status == "queued" || status == "running" }
}

struct ApprovedPlan: Encodable, Sendable {
    struct Member: Encodable, Sendable {
        let employeeId, name, instructions, model: String
    }
    let mode, lead: String
    let staff: [Member]

    init(_ job: Job) {
        mode = job.mode.flatMap { $0.isEmpty ? nil : $0 } ?? "parallel"
        lead = job.lead ?? ""
        staff = (job.handoffs ?? []).map {
            Member(employeeId: $0.employeeId ?? "", name: $0.name, instructions: $0.instructions, model: $0.model ?? "")
        }
    }
}

struct RunRequest: Encodable, Sendable {
    let op = "run"
    let root, id, action: String
    let version: Int?
    let runId: String?
    var approved: ApprovedPlan? = nil
    var ephemeral: Bool?
}

extension Job {
    var schedulable: Bool {
        guard deliverySource == nil, let handoffs, !handoffs.isEmpty else { return false }
        return handoffs.allSatisfy { !($0.employeeId ?? "").isEmpty && !$0.instructions.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    }
}

// One polling chain per workspace/task. A command invalidates any in-flight poll.
@MainActor @Observable
final class Scheduler {
    struct Record {
        var run: RunSnapshot?
        var command: String?
        var error: String?
        var token = UUID()
        var disconnected = false
        var locked: Bool { command != nil || run?.active == true }
    }
    private var records: [RunKey: Record] = [:]
    subscript(key: RunKey) -> Record { records[key] ?? Record() }
    var active: Bool { records.values.contains(where: \.locked) }
    var connectedRun: Bool { records.values.contains { $0.locked && !$0.disconnected } }
    private(set) var archiveFailures: Set<RunKey> = []

    func clearInactive() {
        records = records.filter { $0.value.locked && ($0.value.command != "poll" || $0.value.run?.active == true) }
    }

    func refresh(_ key: RunKey) {
        guard !self[key].locked || self[key].disconnected else { return }
        if !self[key].locked { records[key] = nil }
        request(key, action: "poll")
    }

    func request(_ key: RunKey, action: String, version: Int? = nil, approved: ApprovedPlan? = nil, ephemeral: Bool? = nil) {
        if ["start", "retry"].contains(action) && (approved == nil || ephemeral == nil) { return }
        var state = self[key]
        guard state.command == nil else { return }
        if action == "cancel" {
            guard state.run?.active == true else { return }
        } else if state.locked && !(action == "poll" && state.disconnected) { return }
        let token = UUID()
        state.token = token
        state.command = action
        state.error = nil
        state.disconnected = false
        records[key] = state
        let previous = state.run?.runId
        let known = action == "cancel" || (action == "poll" && state.run?.active == true) ? previous : nil
        let request = RunRequest(root: key.root, id: key.id, action: action,
                                 version: version, runId: action == "retry" ? previous : known, approved: approved, ephemeral: ephemeral)
        Task {
            var failures = 0
            var next = request
            var expected = known
            while self[key].token == token {
                let command = next
                let reply = await Task.detached { Reply.send(command) }.value
                guard var update = records[key], update.token == token else { return }
                update.command = nil
                if let error = reply.error {
                    update.error = error
                    failures += 1
                    if failures >= 3 {
                        update.disconnected = true
                        update.error = error + " 轮询已暂停，请恢复工作区后刷新。"
                    }
                } else if let run = reply.run, run.taskId == key.id, !run.runId.isEmpty,
                          expected == nil || expected == run.runId {
                    failures = 0
                    if !(run.archiveError ?? "").isEmpty { archiveFailures.insert(key) }
                    update.run = run
                    expected = run.runId
                    update.error = nil
                } else if reply.run == nil && command.action == "poll" && expected == nil {
                    update.run = nil
                } else {
                    update.error = "运行记录不匹配，请刷新后核对。"
                    update.run = nil
                }
                records[key] = update
                guard !update.disconnected, update.run?.active == true else { return }
                try? await Task.sleep(for: .milliseconds(reply.error == nil ? 900 : 3000))
                next = RunRequest(root: key.root, id: key.id, action: "poll", version: nil, runId: expected)
            }
        }
    }
}

extension Library {
    var submittingRun: Bool {
        guard form.action == "submit", let root else { return false }
        return scheduler[RunKey(root: root, id: form.id)].locked
    }

    func mayClose() -> Bool {
        if scheduler.connectedRun {
            let alert = NSAlert()
            alert.messageText = "仍有任务正在调度"
            alert.informativeText = "请等待完成，或返回对应任务取消运行后再退出。"
            alert.addButton(withTitle: "知道了")
            alert.runModal()
            return false
        }
        if scheduler.active {
            guard confirm("无法确认任务是否已结束", "工作区连接中断。恢复目录后可刷新或取消任务。强制退出可能中断进程并丢失本次会话未保存的成果。", "仍然退出") else { return false }
        } else if !scheduler.archiveFailures.isEmpty {
            guard confirm("有运行记录归档失败，确认退出？", "重启后可能只能查看较早的记录。请先返回任务核对并保存需要的成果。", "退出") else { return false }
        }
        return canLeave()
    }
}
