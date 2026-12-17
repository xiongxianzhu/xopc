import AppKit

@MainActor
enum MenuBarIcon {
    static func image() -> NSImage {
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { _ in
            // Trace in assets/prism/master.png coordinates, centered on the visible silhouette.
            let scale = CGFloat(17) / 1035
            func point(_ x: CGFloat, _ y: CGFloat) -> NSPoint {
                NSPoint(x: 9 + (x - 631.25) * scale, y: 9 + (y - 639.25) * scale)
            }
            let path = NSBezierPath()
            path.windingRule = .evenOdd
            func curve(_ x1: CGFloat, _ y1: CGFloat, _ x2: CGFloat, _ y2: CGFloat, _ x: CGFloat, _ y: CGFloat) {
                path.curve(to: point(x, y), controlPoint1: point(x1, y1), controlPoint2: point(x2, y2))
            }

            // Head and raised arm.
            path.move(to: point(355, 666))
            curve(303, 623, 272.5, 568, 272.5, 506)
            curve(272.5, 365, 433, 218, 609, 218)
            curve(779, 218, 919, 344, 919, 520)
            curve(919, 551, 914, 579, 905, 604)
            curve(944, 581, 961, 552, 981, 516)
            curve(1002, 478, 1030, 463, 1056, 467.5)
            curve(1085, 472.5, 1094, 497, 1093.5, 533)
            curve(1092, 648, 987, 779, 847, 809)

            // Three trailing arms, including the concave joins.
            curve(815, 956, 672, 1070, 534, 1069.5)
            curve(467, 1069.5, 388, 1038, 388, 983)
            curve(388, 952, 416, 927, 453, 907.5)
            curve(419, 909, 394, 903, 366, 903)
            curve(312, 903, 286, 920, 258, 951)
            curve(232, 980, 193, 963, 182, 927)
            curve(167, 877, 195, 809, 269, 789.5)
            curve(229, 764, 193, 750, 150, 770.5)
            curve(122, 783, 110, 763, 115, 731)
            curve(123, 677, 169, 623.5, 232, 623.5)
            curve(270, 623.5, 314, 641, 355, 666)
            path.close()

            // Tilted eyes cut through the template.
            path.move(to: point(714, 493.5))
            curve(732, 488, 752, 506, 761, 533)
            curve(770, 563, 761, 588, 744, 593)
            curve(725, 598, 705, 579, 697, 551)
            curve(690, 525, 696, 499, 714, 493.5)
            path.close()
            path.move(to: point(854, 427))
            curve(867, 423, 880, 441, 886, 463)
            curve(892, 487, 890, 511, 877, 514)
            curve(864, 518, 850, 500, 844, 476)
            curve(839, 454, 841, 431, 854, 427)
            path.close()

            // Separate four-point spark with rounded tips.
            path.move(to: point(1035, 215))
            curve(1039, 207, 1049, 206, 1054, 216)
            curve(1079, 279, 1074, 274, 1141, 304)
            curve(1151, 309, 1151, 318, 1141, 323)
            curve(1075, 351, 1079, 345, 1051, 414)
            curve(1047, 423, 1037, 423, 1033, 414)
            curve(1007, 346, 1010, 350, 944, 323)
            curve(933, 319, 934, 308, 944, 304)
            curve(1008, 279, 1005, 282, 1035, 215)
            path.close()
            NSColor.black.setFill()
            path.fill()
            return true
        }
        image.isTemplate = true
        return image
    }
}
