import SwiftUI
import VendettaCore

extension UIColor {
    var isLight: Bool {
        var (red, green, blue): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        getRed(&red, green: &green, blue: &blue, alpha: nil)
        return red * 0.3 + green * 0.59 + blue * 0.11 > 0.55
    }
}

/// Only what is on, because each of these costs a little on every frame.
// parity: reader.colours
struct Colours: ViewModifier {
    let options: ReaderOptions

    func body(content: Content) -> some View {
        let warm = Color(red: 1, green: 1 - 0.25 * options.warmth, blue: 1 - 0.6 * options.warmth)
        content
            .when(options.grayscale) { $0.grayscale(1) }
            .when(options.contrast != 1) { $0.contrast(options.contrast) }
            .when(options.inverts) { $0.colorInvert() }
            .when(options.warmth > 0) { $0.colorMultiply(warm) }
    }
}

private extension View {
    @ViewBuilder func when(_ isOn: Bool, _ change: (Self) -> some View) -> some View {
        if isOn { change(self) } else { self }
    }
}
