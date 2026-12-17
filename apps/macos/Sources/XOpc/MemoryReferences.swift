import SwiftUI

extension Library {
    func summarize(_ job: Job) {
        guard !busy, !scheduler.active, let root, job.status == "submitted",
              form.action == "accept", form.id == job.id else { return }
        let ephemeral = SessionPolicy.ephemeral
        guard confirm("总结「\(job.title)」的经验？",
                      "将任务内容、总成果和员工成果发给本机 ChatGPT 执行器，可能发送至外部模型并消耗额度。请先核对敏感内容。结果追加到经验草稿，验收后才写入记忆。\n" + SessionPolicy.notice(ephemeral),
                      "总结经验") else { return }
        let request = Form(action: "summarize", root: root, version: company.version, id: job.id, ephemeral: ephemeral)
        busy = true
        running = true
        warning = nil
        notice = nil
        Task {
            defer { busy = false; running = false }
            let reply = await Task.detached { Reply.send(request) }.value
            guard self.root == root, form.action == "accept", form.id == job.id, company.version == request.version else { return }
            guard reply.error == nil, let result = reply.result?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !result.isEmpty else {
                warning = reply.error ?? "未生成经验，请重试或手动填写。"
                return
            }
            if !form.experience.hasSuffix(result) {
                form.experience += (form.experience.isEmpty ? "" : "\n\n") + result
            }
            if let issue = reply.sessionWarning { warning = issue }
            else { notice = Toast("经验草稿已生成，请核对后验收。") }
        }
    }
}

struct MemoryReferences: View {
    @Bindable var library: Library
    @LocalState private var selecting = false
    @LocalState private var query = ""
    @FocusState private var focused: Bool

    private var candidates: [Note] {
        let assigned = Set(library.company.tasks.filter { $0.status == "accepted" }.map(\.memoryPath))
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return library.notes.filter { note in
            !assigned.contains(note.path) && note.path.lowercased().hasSuffix(".md") &&
            (term.isEmpty || note.title.localizedCaseInsensitiveContains(term) || title(note).localizedCaseInsensitiveContains(term))
        }
    }

    private func title(_ note: Note) -> String {
        let first = note.content.prefix(while: { !$0.isNewline }).prefix(150)
        return first.hasPrefix("# ") ? String(first.dropFirst(2)) : note.title
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button("引用 Markdown 记忆 · \(library.form.memoryPaths.count)", systemImage: "doc.text") {
                query = ""
                selecting = true
            }.buttonStyle(Pill())
            ForEach(library.form.memoryPaths, id: \.self) { path in
                HStack {
                    Text(path).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    IconButton("取消引用 " + path, "xmark", .inline) { library.form.memoryPaths.removeAll { $0 == path } }
                }
            }
        }.sheet(isPresented: $selecting) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("引用 Markdown 记忆 · 已选 \(library.form.memoryPaths.count)").font(.title2.bold())
                    Spacer()
                    IconButton("关闭", "xmark") { selecting = false }.keyboardShortcut(.cancelAction)
                }
                Text("可选择从其他设备同步的记忆。派单时会将所选正文写入任务指令，请核对敏感信息。本地已验收任务请在派单页引用。")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                TextField("搜索记忆标题或文件名", text: $query).textFieldStyle(.plain).focused($focused)
                    .padding(12).modifier(WritingSurface(focused: focused, radius: 20))
                let matches = candidates
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 8) {
                        if matches.isEmpty { Text("没有匹配的记忆。").foregroundStyle(.secondary) }
                        ForEach(matches) { note in
                            let selected = library.form.memoryPaths.contains(note.path)
                            Button {
                                if library.form.memoryPaths.contains(note.path) {
                                    library.form.memoryPaths.removeAll { $0 == note.path }
                                } else {
                                    library.form.memoryPaths.append(note.path)
                                }
                            } label: {
                                HStack {
                                    Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                                    VStack(alignment: .leading, spacing: 5) {
                                        Text(title(note)).font(.headline)
                                        Text(note.path).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                                        Text(note.preview("")).lineLimit(2)
                                    }
                                    Spacer()
                                }.padding(12)
                            }.buttonStyle(Tile(selected: selected, card: true))
                                .accessibilityAddTraits(selected ? .isSelected : [])
                        }
                    }.padding(6)
                }
                HStack {
                    Spacer()
                    Button("完成") { selecting = false }.actionGlass()
                }
            }.padding(20).frame(width: 580, height: 460).background(Atmosphere())
        }
    }
}
