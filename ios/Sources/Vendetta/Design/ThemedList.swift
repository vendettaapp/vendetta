import SwiftUI
import VendettaCore

/// A list in groups, in the colors of the theme. Every list that isn't made of `pageRow`s is one of these, see scripts/parity.ts.
struct ThemedList<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View { List { Rows { content } }.recoloringSeparators(palette).themedBackground(palette).readableList() }
}

extension ThemedList {
    init<Data: RandomAccessCollection, ID: Hashable, Row: View>(_ data: Data, id: KeyPath<Data.Element, ID>, @ViewBuilder row: @escaping (Data.Element) -> Row) where Content == ForEach<Data, ID, Row> {
        self.init { ForEach(data, id: id, content: row) }
    }
}

/// The same for things to fill in.
struct ThemedForm<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View { Form { Rows { content } }.recoloringSeparators(palette).themedBackground(palette).readableList() }
}

/// What a row asks for itself comes before this.
private struct Rows<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View { Group { content }.listRowBackground(palette.group).listRowSeparatorTint(palette.separator) }
}

extension View {
    /// Help and details, in the gray of the theme. That of the system is too faint for small text.
    // parity: app.contrast
    func muted() -> some View { modifier(Muted()) }
    /// UIKit draws the lines between rows, and keeps their color for rows that stay the same when the theme changes.
    func recoloringSeparators(_ palette: Palette) -> some View { background { SeparatorUpdater(color: UIColor(palette.border)).allowsHitTesting(false).accessibilityHidden(true) } }
}
private struct Muted: ViewModifier {
    @Environment(\.palette) private var palette
    func body(content: Content) -> some View { content.foregroundStyle(palette.muted) }
}
private struct SeparatorUpdater: UIViewRepresentable {
    let color: UIColor

    func makeUIView(context: Context) -> UIView { UIView() }
    func updateUIView(_ view: UIView, context: Context) {
        guard context.coordinator.color != color else { return }
        context.coordinator.color = color
        // After SwiftUI handed the new color to the rows.
        Task { [weak view] in
            var above = view?.superview
            for _ in 0..<4 where above != nil {
                if let list = above.flatMap(Self.list) { return list.collectionViewLayout.invalidateLayout() }
                above = above?.superview
            }
        }
    }
    private static func list(in view: UIView) -> UICollectionView? { view as? UICollectionView ?? view.subviews.lazy.compactMap(list).first }

    final class Coordinator { var color: UIColor? }
    func makeCoordinator() -> Coordinator { Coordinator() }
}
