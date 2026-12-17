import SwiftUI

private struct GitRequest: Encodable, Sendable {
    let op = "memoryGit"
    let root, action: String
    var token: String?
    var remoteUrl: String?
}

struct MemoryGitSheet: View {
    let library: Library
    let root: String
    @Environment(\.dismiss) private var dismiss
    @LocalState private var status: Reply?
    @LocalState private var address = ""
    @LocalState private var progress: String?
    @LocalState private var error: String?
    @LocalState private var notice: Toast?
    @FocusState private var focused: Bool

    private var block: String? {
        if library.root != root || library.page != .memory { return "工作区已切换，请重新打开同步面板。" }
        if library.dirty || library.officeDirty { return "请先保存草稿再同步。" }
        if library.scheduler.active { return "请先结束当前调度再同步。" }
        return nil
    }

    private var remote: String { address.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Git 同步").font(.title2.bold())
                Spacer()
                IconButton("刷新本地状态", "arrow.clockwise") { Task { await refresh() } }
                IconButton("关闭", "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
            }.disabled(progress != nil)
            Text("仅推送本地可见的 Markdown，可能包含收件箱等敏感内容。请核对文件并使用私有仓库。拉取不会合并 .xopc 公司数据。")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if let status {
                        if status.initialized == true {
                            Text("分支　" + (status.branch ?? "未知")).font(.headline)
                            if let remote = status.remote, !remote.isEmpty {
                                Text("远端　" + remote).textSelection(.enabled)
                            }
                            Text("本地记录　领先 \(status.ahead ?? 0) · 落后 \(status.behind ?? 0)")
                                .foregroundStyle(.secondary)
                            if let ahead = status.ahead, ahead > 0 {
                                Text("另有 \(ahead) 个未推送的本地提交。推送包含这些提交及其历史内容，文件清单仅展示当前变更。")
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                        if status.initialized != true || status.remote?.isEmpty != false {
                            Text(status.initialized == true ? "设置远端 origin" : "初始化记忆仓库").font(.headline)
                            TextField("远端地址（HTTPS 或 SSH）", text: $address).textFieldStyle(.plain)
                                .focused($focused).padding(12)
                                .modifier(WritingSurface(focused: focused, radius: 22))
                            Text("请勿在地址中填写密码或令牌。").foregroundStyle(.secondary)
                        }
                        if let message = status.message, !message.isEmpty {
                            Text(message).textSelection(.enabled)
                        }
                        if status.initialized == true {
                            let files = status.files ?? []
                            Text("待提交文件 · \(files.count)").font(.headline)
                            LazyVStack(alignment: .leading, spacing: 6) {
                                ForEach(files, id: \.self) { file in
                                    Text(file).font(.callout.monospaced()).textSelection(.enabled)
                                }
                            }
                        }
                    }
                }.padding(6).frame(maxWidth: .infinity, alignment: .leading)
            }.disabled(progress != nil)
            if let reason = block { Text(reason).foregroundStyle(.secondary) }
            if let error {
                Label(error, systemImage: "exclamationmark.triangle").textSelection(.enabled)
                    .lineLimit(4).help(error)
            }
            HStack {
                if let progress {
                    ProgressView().controlSize(.small)
                    Text(progress)
                } else {
                    Text("刷新仅读取本地状态").foregroundStyle(.secondary)
                }
                Spacer()
                if let status {
                    if status.initialized == true && status.remote?.isEmpty == false {
                        Button("拉取") { run("pull", title: "拉取", detail: "将从远端获取更新并修改本地 Markdown 文件。") }
                            .buttonStyle(Pill())
                        Button("提交并推送") { run("push", title: "提交并推送", detail: "将提交文件清单中的变更并向远端推送本地提交。请确认有权共享这些内容。") }
                            .actionGlass()
                    } else {
                        let configured = status.initialized == true
                        let title = configured ? "设置远端" : "初始化"
                        Button(title) {
                            run("init", title: title, detail: configured
                                ? "将为当前仓库添加所填的 origin 远端。"
                                : "将在当前工作区初始化 Git 仓库并设置所填远端。")
                        }.actionGlass().disabled(remote.isEmpty)
                    }
                }
            }.disabled(block != nil || progress != nil || status?.token?.isEmpty != false)
        }
        .padding(22).frame(width: 600, height: 466).background(Atmosphere())
        .toast($notice)
        .interactiveDismissDisabled(progress != nil)
        .task { await refresh() }
    }

    private func refresh() async {
        guard progress == nil else { return }
        progress = "正在读取本地状态…"
        error = nil
        await readStatus()
        progress = nil
    }

    private func readStatus() async {
        let request = GitRequest(root: root, action: "status")
        let response = await Task.detached { Reply.send(request) }.value
        guard response.initialized != nil, let token = response.token, !token.isEmpty, response.error == nil else {
            status = nil
            error = [error, response.error ?? "状态不完整，请刷新后重试。"].compactMap { $0 }.joined(separator: "\n")
            return
        }
        status = response
    }

    private func run(_ action: String, title: String, detail: String) {
        guard !library.busy, progress == nil, block == nil, let status, let token = status.token, !token.isEmpty else { return }
        let destination = action == "init" ? root : [root, status.remote, status.branch].compactMap { $0 }.joined(separator: "\n")
        let summary = action == "push" ? "\n当前变更 \(status.files?.count ?? 0) 个文件，未推送的本地提交 \(status.ahead ?? 0) 个。" : ""
        guard library.confirm("确认" + title + "？", detail + summary + "\n" + destination, title), block == nil else { return }
        let request = GitRequest(root: root, action: action, token: token, remoteUrl: action == "init" ? remote : nil)
        progress = "正在" + title + "…"
        library.busy = true
        error = nil
        notice = nil
        Task {
            defer { progress = nil; library.busy = false }
            let response = await Task.detached { Reply.send(request) }.value
            if let problem = response.error {
                error = problem
            } else {
                notice = Toast(response.message ?? (title + "完成"))
                let folder = root
                if action == "init" || action == "pull" {
                    // Git initialization changes where subsequent acceptance notes are written.
                    let reply = await Task.detached { Reply.send(Form(action: "load", root: folder)) }.value
                    if let company = reply.state, block == nil { library.company = company }
                    else { error = reply.error ?? "请重新加载工作区以更新经验路径。" }
                }
                if action == "pull" {
                    let result = await Task.detached { Core(op: "load", root: folder).call() }.value
                    if let notes = result.notes, block == nil {
                        let path = library.selected?.path
                        library.update(notes)
                        library.project = nil
                        library.query = ""
                        library.display(notes.first { $0.path == path } ?? notes.first)
                    } else {
                        error = result.error ?? "拉取已完成，请手动刷新记忆。"
                    }
                }
            }
            await readStatus()
        }
    }
}
