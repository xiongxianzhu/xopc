import SwiftUI

struct Toast: Identifiable {
    let id = UUID()
    let message: String

    init(_ message: String) { self.message = message }
}

private struct ToastOverlay: ViewModifier {
    @Binding var notice: Toast?
    @AppStorage("xopc.motion") private var motion = true
    @Environment(\.accessibilityReduceMotion) private var reduced
    @Environment(\.colorScheme) private var scheme
    @Environment(\.opcTheme) private var theme

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            ZStack {
                if let toast = notice {
                    HStack(spacing: 9) {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundStyle(theme.accent(scheme)).accessibilityHidden(true)
                        Text(toast.message).font(.body.weight(.medium)).lineLimit(3)
                    }
                    .padding(.horizontal, 17).padding(.vertical, 12)
                    .pane(21)
                    .frame(maxWidth: 480)
                    .transition(.opacity)
                    .task(id: toast.id) {
                        do { try await Task.sleep(for: .seconds(3)) } catch { return }
                        if notice?.id == toast.id { notice = nil }
                    }
                }
            }
            .padding(.horizontal, 24).padding(.bottom, 24)
            .allowsHitTesting(false)
            .animation(motion && !reduced ? .easeOut(duration: 0.15) : nil, value: notice != nil)
        }
    }
}

extension View {
    func toast(_ notice: Binding<Toast?>) -> some View {
        modifier(ToastOverlay(notice: notice))
    }
}
