import SwiftUI
import VendettaCore

/// A list in groups, in the colours of the theme. Every list that isn't made of `pageRow`s is one of these, see scripts/parity.ts.
struct ThemedList<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View { List { Rows { content } }.themedBackground(palette) }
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

    var body: some View { Form { Rows { content } }.themedBackground(palette) }
}

/// What a row asks for itself comes before this.
private struct Rows<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View { Group { content }.listRowBackground(palette.group).listRowSeparatorTint(palette.border) }
}
