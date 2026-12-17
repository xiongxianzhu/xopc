import SwiftUI

struct RunPanel: View {
    @Bindable var library: Library
    let key: RunKey
    let job: Job
    let sessions: [TaskSession]
    @Environment(\.opcTheme) private var theme
    @Environment(\.colorScheme) private var scheme
    @LocalState private var confirmation: String?
    @LocalState private var archives: [RunSnapshot] = []
    @LocalState private var historyOpen = false
    @LocalState private var loading = false
    @LocalState private var historyError: String?
    @LocalState private var selectedID: String?
    private var shown: RunSnapshot? {
        guard let selectedID else { return state.run }
        return archives.first { $0.runId == selectedID && $0.taskId == key.id }
    }
    private var state: Scheduler.Record { library.scheduler[key] }
    private var activePage: Bool {
        library.page == .jobs && library.root == key.root && library.form.id == key.id && library.form.action == "submit"
    }
    private var mode: String {
        Cooperation(rawValue: state.run?.mode ?? job.mode ?? "parallel")?.label ?? "并行分工"
    }
    private var accent: Color { theme.accent(scheme) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Image(systemName: "point.3.connected.trianglepath.dotted")
                    .font(.title2).foregroundStyle(.white).frame(width: 42, height: 42).brandGlass(15)
                VStack(alignment: .leading, spacing: 4) {
                    Text("自动调度").font(.title3.bold())
                    Text("\(mode)  ·  \(job.handoffs?.count ?? 0) 个岗位").foregroundStyle(.secondary)
                }
                Spacer()
                controls
            }
            if let error = state.error {
                HStack {
                    Label(error, systemImage: "exclamationmark.triangle").textSelection(.enabled)
                    Spacer()
                    if !state.locked || state.disconnected {
                        IconButton("刷新运行状态", "arrow.clockwise") { library.scheduler.refresh(key) }
                    }
                }
            }
            archivePicker
            if let run = shown, state.error == nil || selectedID != nil, state.command == nil {
                progress(run)
                archiveStatus(run)
                history(run)
                ForEach(run.workers) { worker in
                    workerView(worker, run: run).id(run.runId + "/" + worker.id)
                }
            } else if job.status == "assigned" {
                Text("每个岗位独立执行，结果由你逐一采纳。启动前可查看发送内容。")
                    .font(.callout).foregroundStyle(.secondary)
            } else {
                Text("未找到运行记录，已保存的个人成果见下方。").foregroundStyle(.secondary)
            }
        }.padding(20).pane(23, tint: theme.sample.opacity(0.09), lifted: true)
        .onChange(of: state.token) { resetHistory() }
        .onChange(of: state.run?.active) { resetHistory() }
        .sheet(isPresented: Binding(get: { confirmation != nil }, set: { if !$0 { confirmation = nil } })) {
            review(confirmation ?? "start")
        }
    }

    @ViewBuilder private var controls: some View {
        if state.command != nil {
            ProgressView().controlSize(.small)
        } else if state.run?.active == true {
            Button("取消运行", systemImage: "stop.fill") {
                if library.confirm("取消当前运行？", "停止排队及运行中的岗位，已成功的成果仍可查看。", "取消运行") {
                    library.scheduler.request(key, action: "cancel")
                }
            }
        } else if job.status == "assigned" && state.error == nil && selectedID == nil {
            if let run = state.run, run.status != "succeeded" {
                Button("重试未完成岗位", systemImage: "arrow.clockwise") { confirmation = "retry" }.actionGlass()
            } else if state.run == nil {
                Button("启动自动调度", systemImage: "play.fill") { confirmation = "start" }.actionGlass()
            }
        }
    }

    private func review(_ action: String) -> some View {
        let retry = action == "retry"
        let approved = ApprovedPlan(job)
        let ephemeral = SessionPolicy.ephemeral
        return VStack(alignment: .leading, spacing: 16) {
            Text(retry ? "确认重试未完成岗位" : "确认启动自动调度").font(.title2.bold())
            Text(job.title + "  ·  " + (Cooperation(rawValue: approved.mode)?.label ?? approved.mode)).font(.headline)
            Text(approved.staff.map(\.name).joined(separator: "、")).lineLimit(2).foregroundStyle(.secondary)
            Text("将逐岗调用 ChatGPT 本地执行器，指令可能包含公司信息、技能和引用经验，并按协作流程向后续岗位传递上游成果。内容可能发送至模型服务并产生费用。只读环境仍可能读取本机资料。")
                .fixedSize(horizontal: false, vertical: true)
            Text("运行结束后，岗位成果与事件将以明文保存到工作区 .xopc/runs。共享目录前请核对敏感信息。")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Text(SessionPolicy.notice(ephemeral)).font(.callout).fixedSize(horizontal: false, vertical: true)
            if retry { Text("已成功的岗位不再执行。请核实此前操作，避免重复。").foregroundStyle(.secondary) }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    ForEach(approved.staff, id: \.employeeId) { h in
                        let retained = retry && state.run?.workers.contains { $0.employeeId == h.employeeId && $0.status == "succeeded" } == true
                        HStack {
                            Text(h.name).font(.headline)
                            if h.employeeId == approved.lead { Text("负责人") }
                            if retained { Text("已成功，本次不执行").foregroundStyle(.secondary) }
                        }
                        Text("模型 · " + (h.model.isEmpty ? "ChatGPT 本地执行器默认配置" : h.model)).font(.callout)
                        Text(h.instructions).textSelection(.enabled).lineSpacing(3).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }.padding(16)
            }.frame(height: 154).pane()
            HStack {
                Spacer()
                IconButton("返回", "chevron.left") { confirmation = nil }.keyboardShortcut(.cancelAction)
                Button(retry ? "确认重试" : "确认发送并执行") {
                    confirmation = nil
                    guard activePage, !library.busy else { return }
                    library.scheduler.request(key, action: action, version: library.company.version, approved: approved, ephemeral: ephemeral)
                }.actionGlass()
            }
        }.padding(24).frame(width: 580).background(Atmosphere())
    }

    @ViewBuilder private func archiveStatus(_ run: RunSnapshot) -> some View {
        if let problem = run.archiveError, !problem.isEmpty {
            Label("归档失败 · " + problem + "。退出前请先保存成果。", systemImage: "exclamationmark.triangle")
                .textSelection(.enabled)
        } else if !run.active && (selectedID != nil || finished(run) != nil) {
            Label("已归档 · .xopc/runs", systemImage: "archivebox")
                .font(.callout.weight(.medium))
        }
        if let date = finished(run) {
            Text("结束时间 · " + date).font(.callout).foregroundStyle(.secondary)
        }
        Text("成果与事件以明文归档，共享工作区前请核对敏感内容。")
            .font(.caption).foregroundStyle(.secondary)
    }

    private func progress(_ run: RunSnapshot) -> some View {
        let succeeded = run.workers.filter { $0.status == "succeeded" }.count
        let ended = run.workers.filter { !["queued", "running"].contains($0.status) }.count
        return VStack(spacing: 8) {
            HStack {
                badge(run.status)
                Spacer()
                Text("已结束 \(ended) / \(run.workers.count) · 成功 \(succeeded)").monospacedDigit()
            }
            ProgressView(value: Double(ended), total: Double(max(1, run.workers.count))).tint(accent)
        }
    }

    private func badge(_ status: String) -> some View {
        let info: (String, String, Color)
        switch status {
        case "succeeded": info = ("成功", "checkmark.circle", .green)
        case "failed": info = ("失败", "exclamationmark.triangle", .red)
        case "cancelled": info = ("已取消", "stop.circle", .secondary)
        case "blocked": info = ("阻塞", "pause.circle", .orange)
        case "running": info = ("运行中", "waveform", accent)
        default: info = ("等待中", "clock", .secondary)
        }
        return Label { Text(info.0) } icon: { Image(systemName: info.1).foregroundStyle(info.2) }.font(.callout.weight(.medium))
    }

    private func workerView(_ worker: RunSnapshot.Worker, run: RunSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                badge(worker.status)
                Text(worker.name).font(.headline)
                Spacer()
                if worker.attempt > 0 { Text("第 \(worker.attempt) 次").foregroundStyle(.secondary) }
                if worker.pid > 0 { Text("PID \(String(worker.pid))").monospacedDigit() }
            }
            usage(worker)
            if !worker.threadId.isEmpty {
                HStack {
                    Text("Thread  " + worker.threadId).font(.caption.monospaced()).textSelection(.enabled)
                    if let session = sessions.first(where: { $0.threadId == worker.threadId }) {
                        SessionActions(library: library, session: session)
                    }
                }
            }
            if worker.status == "blocked", let predecessor = dependency(of: worker, in: run) {
                Text("上游岗位未完成 · " + predecessor).foregroundStyle(.secondary)
            }
            if !worker.error.isEmpty {
                Text(worker.error).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            if !worker.result.isEmpty {
                DisclosureGroup("查看成果") {
                    Text(worker.result).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                }
                if job.status == "assigned" && worker.status == "succeeded" {
                    Button("采纳至个人草稿", systemImage: "text.badge.plus") { adopt(worker, runID: run.runId) }
                }
            }
        }.padding(.vertical, 5)
    }

    private func dependency(of worker: RunSnapshot.Worker, in run: RunSnapshot) -> String? {
        switch run.mode {
        case "lead": return run.workers.first { $0.id == job.lead }?.name
        case "review": return run.workers.first?.name
        case "sequence", "custom": return run.workers.prefix { $0.id != worker.id }.last?.name
        default: return nil
        }
    }

    private func adopt(_ worker: RunSnapshot.Worker, runID: String) {
        guard activePage, !library.busy, state.command == nil, state.error == nil || selectedID != nil,
              shown?.runId == runID, shown?.taskId == key.id,
              shown?.workers.contains(where: { $0.employeeId == worker.id && $0.status == "succeeded" && $0.result == worker.result }) == true,
              let member = job.handoffs?.first(where: { $0.employeeId == worker.employeeId }) else { return }
        let previous = library.deliveries[worker.id] ?? member.result ?? ""
        if previous == worker.result || previous.hasSuffix("\n\n" + worker.result) {
            library.notice = Toast("该成果已在个人草稿或已保存内容中")
            return
        }
        library.deliveries[worker.id] = previous.isEmpty ? worker.result : previous + "\n\n" + worker.result
        library.notice = Toast("已采纳到" + worker.name + "的个人草稿。请在下方保存个人成果后汇总。")
        library.warning = nil
    }

    private func finished(_ run: RunSnapshot) -> String? {
        guard let timestamp = run.finishedAt, timestamp > 0 else { return nil }
        return Date(timeIntervalSince1970: Double(timestamp)).formatted(date: .abbreviated, time: .standard)
    }

    private func usage(_ worker: RunSnapshot.Worker) -> some View {
        let model = worker.model.flatMap { $0.isEmpty ? nil : $0 } ?? "ChatGPT 本地执行器默认配置"
        func amount(_ value: UInt64?) -> String { value?.formatted() ?? "未提供" }
        return VStack(alignment: .leading, spacing: 4) {
            Text("模型 · " + model).textSelection(.enabled)
            Text("Token  输入 " + amount(worker.inputTokens) + "（含缓存 " + amount(worker.cachedInputTokens) + "） · 输出 " + amount(worker.outputTokens))
                .monospacedDigit()
        }.font(.callout).foregroundStyle(.secondary)
    }

    private func resetHistory() {
        archives = []
        historyOpen = false
        selectedID = nil
        loading = false
        historyError = nil
    }

    private func loadHistory() {
        guard !loading, !state.locked else { return }
        resetHistory()
        loading = true
        historyOpen = true
        let token = state.token
        let request = RunRequest(root: key.root, id: job.id, action: "history", version: nil, runId: nil)
        Task {
            let reply = await Task.detached { Reply.send(request) }.value
            guard library.root == key.root, library.page == .jobs, library.form.id == key.id,
                  token == state.token else { return }
            loading = false
            guard let records = reply.history, reply.error == nil,
                  Set(records.map(\.runId)).count == records.count,
                  records.allSatisfy({ !$0.active && $0.taskId == key.id && !$0.runId.isEmpty }) else {
                historyError = reply.error ?? "运行历史无效，请核对工作区。"
                return
            }
            archives = records
        }
    }

    @ViewBuilder private var archivePicker: some View {
        HStack {
            IconButton(historyOpen ? "收起历史" : "运行历史", historyOpen ? "chevron.up" : "clock.arrow.circlepath") {
                if historyOpen { resetHistory() } else { loadHistory() }
            }.disabled(loading || state.locked)
            if loading { ProgressView().controlSize(.small) }
            if selectedID != nil {
                Text("正在回看历史记录").foregroundStyle(.secondary)
                Spacer()
                IconButton("返回最新记录", "arrow.uturn.backward") { selectedID = nil }
            } else if historyOpen && !loading {
                Text("最新在前").foregroundStyle(.secondary)
                Spacer()
                IconButton("刷新历史", "arrow.clockwise") { loadHistory() }
            }
        }
        if historyOpen && !loading {
            if let historyError {
                Text(historyError).textSelection(.enabled)
            } else if archives.isEmpty {
                Text("暂无已归档的运行记录").foregroundStyle(.secondary)
            } else {
                ScrollView {
                    LazyVStack(spacing: 7) {
                        ForEach(archives, id: \.runId) { run in
                            Button { selectedID = run.runId } label: {
                                HStack {
                                    badge(run.status)
                                    Text(finished(run) ?? "结束时间未提供")
                                    Spacer()
                                    Text(run.runId).font(.caption.monospaced()).lineLimit(1).truncationMode(.middle)
                                }.padding(11)
                            }.buttonStyle(Tile(selected: selectedID == run.runId, radius: 16))
                        }
                    }
                }.frame(height: min(157, CGFloat(archives.count) * 50))
            }
        }
    }

    private func history(_ run: RunSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("运行事件 · \(run.events.count)").font(.headline)
                Spacer()
                Text("最新在前").font(.caption).foregroundStyle(.secondary)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 7) {
                    ForEach(run.events.reversed()) { event in
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text(Date(timeIntervalSince1970: Double(event.at)), format: .dateTime.hour().minute().second())
                                .monospacedDigit().foregroundStyle(.secondary)
                            Text(run.workers.first { $0.id == event.employeeId }?.name ?? "调度").fontWeight(.medium)
                            Text(event.message).textSelection(.enabled)
                        }.font(.callout)
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.frame(height: min(155, CGFloat(max(1, run.events.count)) * 29))
            Text("运行 ID  " + run.runId).font(.caption.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
        }
    }
}
