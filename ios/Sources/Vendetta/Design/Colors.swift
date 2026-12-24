import SwiftUI
import VendettaCore

extension Color {
    /// Whether dark text reads better on it.
    var isBright: Bool { luminance > 0.4 }
    private var luminance: Double {
        let c = resolve(in: EnvironmentValues())
        return Double(0.2126 * c.linearRed + 0.7152 * c.linearGreen + 0.0722 * c.linearBlue)
    }
    var parts: [Double] {
        let c = resolve(in: EnvironmentValues())
        return [c.red, c.green, c.blue].map(Double.init)
    }
    /// `#rrggbb`
    var hex: String {
        let c = resolve(in: EnvironmentValues())
        return "#" + [c.red, c.green, c.blue].map { String(format: "%02x", Int((min(max($0, 0), 1) * 255).rounded())) }.joined()
    }
    /// `#rrggbb` or `#rrggbbaa`
    nonisolated init?(hex: String) {
        let digits = hex.drop { $0 == "#" }
        guard var value = UInt64(digits, radix: 16), digits.count == 6 || digits.count == 8 else { return nil }
        if digits.count == 6 { value = value << 8 | 0xff }
        func part(_ shift: UInt64) -> Double { Double(value >> shift & 0xff) / 255 }
        self.init(.sRGB, red: part(24), green: part(16), blue: part(8), opacity: part(0))
    }
}
