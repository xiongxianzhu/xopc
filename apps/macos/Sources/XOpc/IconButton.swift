import SwiftUI

/// A stable hit area and the same action name for hover and VoiceOver.
struct IconButton: View {
    enum Kind { case standard, primary, inline }
    let title: String
    let symbol: String
    let kind: Kind
    let shortcut: String
    let action: () -> Void

    init(_ title: String, _ symbol: String, _ kind: Kind = .standard,
         shortcut: String = "", action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.kind = kind
        self.shortcut = shortcut
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
        }
        .buttonStyle(IconStyle(kind: kind))
        .focusEffectDisabled()
        .accessibilityLabel(title)
        .help(shortcut.isEmpty ? title : title + "  " + shortcut)
    }
}

private struct IconStyle: ButtonStyle {
    let kind: IconButton.Kind
    @Environment(\.isFocused) private var focused
    @Environment(\.isEnabled) private var enabled
    @Environment(\.colorScheme) private var scheme
    @Environment(\.opcTheme) private var theme
    @LocalState private var hover = false

    func makeBody(configuration: Configuration) -> some View {
        let size: CGFloat = kind == .primary ? 40 : kind == .inline ? 32 : 34
        let over = enabled && hover
        let hasFocus = enabled && focused
        configuration.label
            .font(.system(size: kind == .primary ? 17 : 15, weight: hasFocus ? .heavy : .medium))
            .foregroundStyle(kind == .primary || hasFocus ? theme.accent(scheme) : Color.primary)
            .frame(width: size, height: size)
            .background(theme.sample.opacity(over ? 0.14 : 0), in: Circle())
            .contentShape(Circle())
            .opacity(!enabled ? 0.4 : configuration.isPressed ? 0.68 : 1)
            .modifier(ButtonFeedback(hover: over, pressed: configuration.isPressed))
            .onHover { hover = $0 }
    }
}
