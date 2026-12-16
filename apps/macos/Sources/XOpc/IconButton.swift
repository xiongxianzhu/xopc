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
        .accessibilityLabel(title)
        .help(shortcut.isEmpty ? title : title + "  " + shortcut)
    }
}

private struct IconStyle: ButtonStyle {
    let kind: IconButton.Kind
    @Environment(\.isFocused) private var focused
    @Environment(\.isEnabled) private var enabled
    @Environment(\.opcTheme) private var theme
    @LocalState private var hover = false

    func makeBody(configuration: Configuration) -> some View {
        let size: CGFloat = kind == .primary ? 40 : kind == .inline ? 32 : 34
        let highlighted = kind == .primary || focused
        let inverted = kind == .primary && enabled && focused
        let over = enabled && hover
        configuration.label
            .font(.system(size: kind == .primary ? 17 : 15, weight: .medium))
            .foregroundStyle(inverted ? Color.black : highlighted ? Color.white : .primary)
            .frame(width: size, height: size)
            .background {
                if inverted {
                    Circle().fill(theme.accent(.dark))
                } else if highlighted {
                    Color.clear.brandGlass(size / 2)
                } else if kind == .standard {
                    Color.clear.pane(size / 2, tint: theme.sample.opacity(over ? 0.18 : 0.055))
                } else if over {
                    Circle().fill(theme.sample.opacity(0.14))
                }
            }
            .contentShape(Circle())
            .opacity(!enabled ? 0.4 : configuration.isPressed ? 0.68 : 1)
            .brightness(highlighted && over ? -0.04 : 0)
            .modifier(ButtonFeedback(hover: over, pressed: configuration.isPressed))
            .onHover { hover = $0 }
    }
}
