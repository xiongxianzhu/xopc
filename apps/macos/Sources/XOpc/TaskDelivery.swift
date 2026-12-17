import SwiftUI

struct TaskDelivery: View {
    @Bindable var library: Library
    let job: Job
    private var editable: Bool { job.status == "assigned" }
    private var members: [Job.Handoff] { job.handoffs ?? [] }
    private var saved: Int { members.filter { !($0.result ?? "").isEmpty }.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if job.deliverySource == nil { actions(nil) }
            if editable {
                Text("ChatGPT 将接收对应指令，可能消耗额度。手动执行可复制指令。")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if !members.isEmpty {
                HStack {
                    Text("个人交付").font(.headline)
                    Text("已保存 \(saved) / \(members.count)").foregroundStyle(.secondary)
                    Spacer()
                    if editable {
                        Button("汇总到总成果", systemImage: "text.append") { library.merge(job) }
                            .disabled(saved == 0)
                    }
                }
            }
        }.padding(.vertical, 6)
        ForEach(Array(members.enumerated()), id: \.offset) { index, h in
            member(h, index: index)
        }
    }

    @ViewBuilder private func member(_ h: Job.Handoff, index: Int) -> some View {
        let id = h.employeeId ?? ""
        let prior = h.result ?? ""
        let dirty = library.deliveries[id] != nil
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("\(index + 1) · " + h.name).font(.headline)
                Spacer()
                Text(dirty ? "未保存" : prior.isEmpty ? "暂无成果" : "已保存").foregroundStyle(.secondary)
            }
            if job.deliverySource == nil { actions(h) }
            if editable && !id.isEmpty {
                PersonalDraft(text: Binding(get: { library.deliveries[id] ?? prior }, set: { value in
                    guard library.form.id == job.id, library.form.action == "submit" else { return }
                    library.deliveries[id] = value.utf8.elementsEqual(prior.utf8) ? nil : value
                }), name: h.name)
                HStack {
                    Spacer()
                    if dirty {
                        IconButton("还原个人成果", "arrow.uturn.backward") {
                            if library.confirm("还原该员工成果？", "当前个人草稿将被放弃。", "还原") {
                                library.deliveries[id] = nil
                            }
                        }
                    }
                    IconButton("保存个人成果 · " + h.name, "checkmark", .primary) { library.deliver(h) }
                        .disabled(!dirty)
                }
            } else if !prior.isEmpty {
                Text(prior).textSelection(.enabled).lineSpacing(4)
            } else if id.isEmpty {
                Text("旧任务未记录员工 ID，可直接提交整单成果。").foregroundStyle(.secondary)
            }
        }.frame(maxWidth: .infinity, alignment: .leading).padding(18).pane(22)
    }

    @ViewBuilder private func actions(_ member: Job.Handoff?) -> some View {
        let instructions = member?.instructions ?? job.instructions
        let whole = member == nil
        DisclosureGroup(whole ? "整单原始指令" : "岗位原始指令") {
            Text(instructions).textSelection(.enabled).lineSpacing(4)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 10)
        }
        HStack {
            IconButton(whole ? "复制完整指令" : "复制个人指令 · " + (member?.name ?? ""), "doc.on.doc") {
                NSPasteboard.general.clearContents()
                if NSPasteboard.general.setString(instructions, forType: .string) {
                    library.notice = Toast("已复制指令，未自动执行")
                } else {
                    library.notice = nil
                    library.warning = "复制失败，请手动选择指令。"
                }
            }
            if editable && !library.submittingRun && (whole ? !job.schedulable : !(member?.employeeId ?? "").isEmpty) {
                Button(whole ? "交给 ChatGPT" : "单独交给 ChatGPT", systemImage: "paperplane") {
                    library.dispatch(job, member: member)
                }
            }
        }
    }
}

private struct PersonalDraft: View {
    @Binding var text: String
    let name: String
    @FocusState private var focused: Bool

    var body: some View {
        TextEditor(text: $text).frame(minHeight: 110).scrollContentBackground(.hidden)
            .font(.system(size: 15)).focused($focused).padding(12)
            .modifier(WritingSurface(focused: focused, radius: 16))
            .accessibilityLabel(name + "的个人成果")
    }
}
