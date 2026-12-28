import SwiftUI
import VendettaCore

/// A button of the bar at the bottom while several things are picked.
struct SelectionLabel: View {
    let text: String
    let symbol: String
    @Environment(\.isEnabled) private var isEnabled
    init(_ text: String, _ symbol: String) { (self.text, self.symbol) = (text, symbol) }

    var body: some View {
        VStack(spacing: 3) {
            Image(systemName: symbol).font(.body.weight(.medium)).frame(height: 20)
            // Some languages need two lines.
            Text(text).font(.caption2.weight(.medium)).lineLimit(2).multilineTextAlignment(.center).minimumScaleFactor(0.8)
        }
        // As in the system's own bars, which show a button in large when it is held.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityShowsLargeContentViewer()
        .opacity(isEnabled ? 1 : 0.35)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .top)
        .contentShape(.rect)
    }
}

extension View {
    func selectionBar(_ palette: Palette) -> some View {
        buttonStyle(.plain)
            .foregroundStyle(palette.text)
            .padding(.vertical, 6)
            .pill(prominent: false, palette: palette)
            .padding(.horizontal, Sizes.margin)
            .padding(.bottom, 8)
    }
}

/// The mark on a series while several are being picked.
struct SelectionMark: ViewModifier {
    /// Nil outside of selecting.
    let isOn: Bool?
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        content.overlay(alignment: .topLeading) {
            if let isOn {
                Image(systemName: isOn ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(isOn ? palette.onPrimary : .white, palette.primary)
                    .background(.black.opacity(isOn ? 0 : 0.35), in: .circle)
                    .padding(5)
                    .accessibilityHidden(true)
            }
        }
    }
}
