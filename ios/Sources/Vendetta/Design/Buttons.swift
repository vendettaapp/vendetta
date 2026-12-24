import SwiftUI
import VendettaCore

struct PressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(.rect)
            .opacity(configuration.isPressed ? 0.7 : 1)
            .scaleEffect(configuration.isPressed ? 0.98 : 1)
            .animation(.snappy(duration: 0.2), value: configuration.isPressed)
    }
}

/// A white symbol on a coloured tile. For rows that lead to a screen, everywhere in the app.
// parity: app.tiles
struct TileLabel: LabelStyle {
    let color: Color
    @ScaledMetric private var size = Sizes.tile

    init(color: Color?) { self.color = color ?? .gray }
    init(_ screen: SettingsScreen) { self.init(color: Color(hex: screen.color())) }

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Sizes.margin) {
            // Small enough that wide symbols keep some room, as in the system's settings.
            configuration.icon
                .font(.system(size: size * 0.42, weight: .medium))
                .foregroundStyle(.white)
                .frame(width: size, height: size)
                .background(color, in: .rect(cornerRadius: size * 0.24, style: .continuous))
                .accessibilityHidden(true)
            configuration.title
        }
        .alignmentGuide(.listRowSeparatorLeading) { _ in size + Sizes.margin }
    }
}
