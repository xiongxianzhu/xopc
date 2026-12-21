import SwiftUI

enum Theme: String, CaseIterable, Sendable {
    case ocean, jade, iris, rose, amber, graphite

    private var palette: (name: String, ink: UInt32, sample: UInt32, glow: UInt32) {
        switch self {
        case .ocean:    ("海蓝", 0x145AB6, 0x3987ED, 0x94C8FF)
        case .jade:     ("翡翠", 0x126353, 0x219A7A, 0x87DAB9)
        case .iris:     ("鸢紫", 0x6541B8, 0x916AE8, 0xC6AFFF)
        case .rose:     ("玫瑰", 0xA12B5A, 0xDB5989, 0xFFABC8)
        case .amber:    ("琥珀", 0x8C4D08, 0xD18A32, 0xFFCC86)
        case .graphite: ("石墨", 0x434C5D, 0x748398, 0xC4CDDE)
        }
    }

    private func rgb(_ value: UInt32) -> Color {
        Color(red: Double(value >> 16) / 255, green: Double(value >> 8 & 255) / 255, blue: Double(value & 255) / 255)
    }

    var name: String { palette.name }
    var ink: Color { rgb(palette.ink) }
    var sample: Color { rgb(palette.sample) }
    func accent(_ scheme: ColorScheme) -> Color { scheme == .dark ? rgb(palette.glow) : ink }
}

private enum ThemeKey: EnvironmentKey {
    static let defaultValue = Theme.ocean
}

extension EnvironmentValues {
    var opcTheme: Theme {
        get { self[ThemeKey.self] }
        set { self[ThemeKey.self] = newValue }
    }
}

struct ThemePicker: View {
    @Binding var theme: Theme
    @Environment(\.accessibilityReduceTransparency) private var solid

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("主题色").font(.headline)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 3), spacing: 10) {
                ForEach(Theme.allCases, id: \.self) { choice in
                    let selected = theme == choice
                    Button { theme = choice } label: {
                        HStack(spacing: 10) {
                            Circle().fill(choice.sample).frame(width: 21, height: 21)
                                .shadow(color: choice.sample.opacity(solid ? 0 : 0.28), radius: 4, y: 2)
                            Text(choice.name).font(.system(size: 14, weight: selected ? .bold : .medium))
                                .foregroundStyle(.primary)
                        }.frame(maxWidth: .infinity, minHeight: 49)
                    }
                    .buttonStyle(Tile(selected: selected, radius: 18, card: true))
                    .environment(\.opcTheme, choice)
                    .accessibilityAddTraits(selected ? .isSelected : [])
                }
            }
        }
    }
}

enum AppAppearance: String, CaseIterable {
    case light, dark, system
    static let key = "xopc.appearance"

    var title: String {
        switch self {
        case .light: "浅色"
        case .dark: "深色"
        case .system: "跟随系统"
        }
    }

    var icon: String {
        switch self {
        case .light: "sun.max"
        case .dark: "moon"
        case .system: "circle.lefthalf.filled"
        }
    }

    @MainActor func apply() {
        let appearance: NSAppearance?
        switch self {
        case .light: appearance = NSAppearance(named: .aqua)
        case .dark: appearance = NSAppearance(named: .darkAqua)
        case .system: appearance = nil
        }
        // Update regular app windows only. NSApp.windows can also contain the
        // private window that hosts an NSStatusItem, which must keep the menu
        // bar's system appearance.
        for window in NSApp.windows where window.isMainWindow || window.canBecomeKey {
            window.appearance = appearance
            window.attachedSheet?.appearance = appearance
        }
    }
}
