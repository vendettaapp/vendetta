import SwiftUI
import VendettaCore

extension UIColor {
    var isLight: Bool {
        var (red, green, blue): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        getRed(&red, green: &green, blue: &blue, alpha: nil)
        return red * 0.3 + green * 0.59 + blue * 0.11 > 0.55
    }
}

extension UIColor {
    /// The inverted color. Unlike `View.inverted` it also inverts the hue, which doesn't matter for paper.
    var inverted: UIColor {
        var (red, green, blue): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        getRed(&red, green: &green, blue: &blue, alpha: nil)
        return UIColor(red: 1 - red, green: 1 - green, blue: 1 - blue, alpha: 1)
    }
}

extension UIScrollView {
    /// The system darkens the page behind the status bar, which would become a light strip with inverted colors.
    func hideEdgeEffects() {
        if #available(iOS 26, *) { [topEdgeEffect, bottomEdgeEffect].forEach { $0.isHidden = true } }
    }
}

/// Applies only the enabled filters, as each one costs time in every frame.
// parity: reader.colours
struct ColorFilters: ViewModifier {
    let options: ReaderOptions

    func body(content: Content) -> some View {
        let warmColor = Color(red: 1, green: 1 - 0.25 * options.warmth, blue: 1 - 0.6 * options.warmth)
        content
            .when(options.isGrayscale) { $0.grayscale(1) }
            .when(options.contrast != 1) { $0.contrast(options.contrast) }
            .inverted(options.invertsAll())
            .when(options.warmth > 0) { $0.colorMultiply(warmColor) }
    }
}

extension View {
    /// Inverts the brightness and keeps the hue. Applied twice, it restores the original.
    func inverted(_ isOn: Bool) -> some View { when(isOn) { $0.colorInvert().hueRotation(.degrees(180)) } }
}
private extension View {
    @ViewBuilder func when(_ isOn: Bool, _ transform: (Self) -> some View) -> some View {
        if isOn { transform(self) } else { self }
    }
}
