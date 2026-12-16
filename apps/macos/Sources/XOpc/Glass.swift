import SwiftUI

// Keep SwiftUI's property wrapper on command-line toolchains without SwiftUIMacros.
typealias LocalState<T> = SwiftUI.State<T>

let graphiteCard = Color(red: 35 / 255, green: 36 / 255, blue: 41 / 255)

struct Atmosphere: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let graphite = Color(red: 23 / 255, green: 24 / 255, blue: 28 / 255)
        let porcelain = Color(red: 245 / 255, green: 246 / 255, blue: 248 / 255)
        return (scheme == .dark ? graphite : porcelain)
            .allowsHitTesting(false).accessibilityHidden(true).ignoresSafeArea()
    }
}

private struct Pane: ViewModifier {
    @Environment(\.opcTheme) private var theme
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceTransparency) private var solid
    let radius: CGFloat
    let tint: Color?
    let lifted: Bool

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let pigment = tint ?? theme.sample.opacity(scheme == .dark ? 0.048 : 0.036)
        let shadow = scheme == .dark ? Color.black : theme.ink
        content.background {
            ZStack {
                if solid {
                    shape.fill(scheme == .dark ? graphiteCard : Color.white)
                } else if #available(macOS 26.0, *) {
                    Color.clear.glassEffect(.regular, in: shape)
                } else {
                    shape.fill(.thinMaterial)
                }
                // The system neutralizes glass when the window resigns key status.
                // This independent layer keeps the selected theme visible.
                shape.fill(pigment)
                if lifted && !solid {
                    GeometryReader { proxy in
                        let width = proxy.size.width
                        let depth = min(86, proxy.size.height * 0.63)
                        Ellipse()
                            .fill(.white.opacity(scheme == .dark ? 0.135 : 0.54))
                            .frame(width: width * 1.31, height: depth)
                            .rotationEffect(.degrees(-10))
                            .position(x: width * 0.32, y: -depth * 0.21)
                            .blur(radius: 5)
                        Ellipse()
                            .fill(theme.sample.opacity(scheme == .dark ? 0.21 : 0.16))
                            .frame(width: width * 0.78, height: depth * 1.3)
                            .position(x: width * 0.93, y: depth * 0.08)
                            .blur(radius: 22)
                    }.clipShape(shape).allowsHitTesting(false)
                }
            }
            .shadow(color: shadow.opacity(solid ? 0 : (lifted ? 0.135 : 0.055)), radius: lifted ? 7 : 3, y: lifted ? 4 : 2)
        }
    }
}

extension View {
    func pane(_ radius: CGFloat = 20, tint: Color? = nil, lifted: Bool = false) -> some View {
        modifier(Pane(radius: radius, tint: tint, lifted: lifted))
    }

    func brandGlass(_ radius: CGFloat) -> some View {
        modifier(BrandGlass(radius: radius))
    }

    func actionGlass(_ active: Bool = true) -> some View { modifier(ActionGlass(active: active)) }
}

private struct BrandGlass: ViewModifier {
    @Environment(\.opcTheme) private var theme
    @Environment(\.accessibilityReduceTransparency) private var solid
    let radius: CGFloat

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        content.background {
            ZStack {
                shape.fill(theme.ink)
                if #available(macOS 26.0, *), !solid {
                    Color.clear.glassEffect(.clear.tint(theme.ink), in: shape)
                    shape.fill(theme.ink.opacity(0.76))
                }
            }.shadow(color: theme.ink.opacity(solid ? 0 : 0.19), radius: 5, y: 3)
        }
    }
}

private struct ActionGlass: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var solid
    let active: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if #available(macOS 26.0, *), !solid {
            if active {
                content.buttonStyle(PrimaryAction())
            } else {
                content.buttonStyle(.glass).buttonBorderShape(.capsule).controlSize(.large)
            }
        } else {
            if active { content.buttonStyle(PrimaryAction()) }
            else { content.buttonStyle(Pill()) }
        }
    }
}

private struct PrimaryAction: ButtonStyle {
    @Environment(\.opcTheme) private var theme
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @LocalState private var hover = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.system(size: 14, weight: .semibold))
            .foregroundStyle(.white).padding(.horizontal, 19).frame(minHeight: 40)
            .brandGlass(24)
            .brightness(hover || focused ? -0.03 : 0)
            .contentShape(Capsule())
            .opacity(!enabled ? 0.45 : configuration.isPressed ? 0.74 : 1)
            .modifier(ButtonFeedback(hover: hover, pressed: configuration.isPressed))
            .onHover { hover = $0 }
    }
}

struct Pill: ButtonStyle {
    @Environment(\.opcTheme) private var theme
    var active = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.isFocused) private var focused
    @LocalState private var hover = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.fontWeight(active ? .semibold : .medium).padding(.horizontal, 11)
            .accessibilityAddTraits(active ? .isSelected : [])
            .frame(minWidth: 34, minHeight: 34)
            .foregroundStyle(active || focused ? .white : Color.primary)
            .pane(22, tint: active || focused ? theme.ink : theme.sample.opacity(hover ? 0.145 : 0.048))
            .contentShape(Capsule())
            .opacity(!enabled ? 0.4 : configuration.isPressed ? 0.64 : hover ? 0.87 : 1)
            .modifier(ButtonFeedback(hover: hover, pressed: configuration.isPressed))
            .onHover { hover = $0 }
    }
}

struct Tile: ButtonStyle {
    @Environment(\.opcTheme) private var theme
    var selected = false
    var radius: CGFloat = 18
    var floating = false
    var card = false
    var cursor = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.isFocused) private var focused
    @LocalState private var hover = false
    func makeBody(configuration: Configuration) -> some View {
        let emphasis = focused || cursor
        let base = configuration.isPressed ? 0.32 : emphasis ? (selected ? 0.32 : 0.225) :
            selected ? (hover ? 0.245 : 0.185) : (hover ? 0.105 : 0)
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        configuration.label.contentShape(shape)
            .background {
                if card || floating {
                    let tint = theme.sample.opacity(selected ? (emphasis ? 0.4 : 0.33) : max(base, floating ? 0.135 : 0.038))
                    Color.clear.pane(radius, tint: tint, lifted: floating)
                } else {
                    shape.fill(theme.accent(scheme).opacity(base))
                }
            }
            .accessibilityAddTraits(selected ? .isSelected : [])
            .modifier(ButtonFeedback(hover: hover, pressed: configuration.isPressed))
            .onHover { hover = $0 }
    }
}

struct WritingSurface: ViewModifier {
    @Environment(\.opcTheme) private var theme
    @Environment(\.colorScheme) private var scheme
    let focused: Bool
    let radius: CGFloat
    func body(content: Content) -> some View {
        let surface = scheme == .dark ? graphiteCard : .white
        content
            .padding(.trailing, 20)
            .background(surface, in: RoundedRectangle(cornerRadius: radius))
            .overlay {
                RoundedRectangle(cornerRadius: radius).fill(theme.sample.opacity(focused ? 0.09 : 0))
                    .allowsHitTesting(false)
            }
            .overlay(alignment: .topTrailing) {
                if focused {
                    Image(systemName: "pencil.circle.fill").foregroundStyle(theme.accent(scheme))
                        .padding(10).allowsHitTesting(false).accessibilityHidden(true)
                }
            }
    }
}

struct ButtonFeedback: ViewModifier {
    @AppStorage("xopc.motion") private var motion = true
    @Environment(\.accessibilityReduceMotion) private var reduced
    @Environment(\.isEnabled) private var enabled
    let hover: Bool
    let pressed: Bool

    func body(content: Content) -> some View {
        let animate = motion && !reduced && enabled
        content
            .scaleEffect(animate && pressed ? 0.98 : 1)
            .animation(animate ? .easeOut(duration: 0.15) : nil, value: hover)
            .animation(animate ? .smooth(duration: 0.14) : nil, value: pressed)
    }
}
