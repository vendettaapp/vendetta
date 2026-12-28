import SwiftUI
import VendettaCore

/// What stands below the header until a series is there: its numbers, the button to track it, tabs and a text.
struct SeriesPlaceholder: View {
    /// Whether the last page of this tracker had them above its tabs. Nothing before the first one.
    let hasNumbers: Bool?
    let hasButton: Bool
    @Environment(\.palette) private var palette
    @State private var isDimmed = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            // With facts next to the cover, most trackers have none.
            if hasNumbers ?? (palette.style.header != .facts) { HStack(spacing: Sizes.gap) { ForEach(0..<4, id: \.self) { _ in block(36).frame(maxWidth: .infinity) } } }
            if hasButton { palette.control.fill(palette.fill).frame(height: 48) }
            block(36)
            VStack(alignment: .leading, spacing: 10) {
                ForEach(0..<5, id: \.self) { _ in block(13) }
                block(13).frame(width: 180)
            }
        }
        .padding(.horizontal, Sizes.margin)
        .opacity(isDimmed ? 0.45 : 0.9)
        .onAppear { if !reduceMotion { withAnimation(.easeInOut(duration: 0.9).repeatForever()) { isDimmed = true } } }
        .accessibilityElement()
        .accessibilityLabel(T.page.loading2)
    }
    private func block(_ height: CGFloat) -> some View {
        RoundedRectangle(cornerRadius: min(palette.cornerRadius, height / 3)).fill(palette.fill).frame(height: height)
    }
}

/// The component that is coming, in the same style, with gray bars for its words.
struct PlaceholderView: View {
    let shape: Component
    @State private var isDimmed = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ComponentView(component: shape.sample(), section: "loading")
            .redacted(reason: .placeholder)
            .allowsHitTesting(false)
            .opacity(isDimmed ? 0.4 : 0.8)
            .onAppear { if !reduceMotion { withAnimation(.easeInOut(duration: 0.9).repeatForever()) { isDimmed = true } } }
            .accessibilityElement()
            .accessibilityLabel(T.page.loading2)
    }
}
