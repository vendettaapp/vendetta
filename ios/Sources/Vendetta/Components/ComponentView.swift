import SwiftUI
import VendettaCore

/// Draws any component a plugin can return. What it looks like comes from the style, in one place for each.
// parity: page.more-components
struct ComponentView: View {
    let component: Component
    /// Tells equal covers in different sections apart.
    let section: String
    @Environment(ChapterListModel.self) private var chapters: ChapterListModel?

    var body: some View {
        switch component {
        case .series(let set): SeriesView(set: set, section: section)
        case .collections(let set): CollectionsView(items: set.items, layout: set.layout)
        case .links(let set): LinksView(set: set)
        case .chips(let set): ChipsView(set: set)
        case .header(let set): SeriesHeader(set)
        case .people(let set): PeopleView(items: set.items, layout: set.layout)
        case .numbers(let set): NumbersView(set: set)
        case .facts(let set): FactList(rows: set.rows)
        case .text(let set): TextView(set: set)
        case .comments(let set): CommentsView(set: set, section: section)
        case .images(let set): GalleryView(items: set.items, layout: set.layout)
        case .buttons(let set): ActionRow(buttons: set.buttons)
        case .chapters: if let chapters { ChapterList(model: chapters) }
        case .unsupported: EmptyView()
        }
    }
}

extension Component {
    /// Nothing yet, but in the shape it will have.
    static func placeholderShape(_ layout: SeriesLayout) -> Component {
        .series(SeriesSet(items: [], groups: [], layout: layout, size: .medium, ranked: false, rows: 3, days: false, library: nil))
    }
}

extension View {
    /// What would only be a dark box while there is nothing in it.
    func hiddenWhileLoading() -> some View { modifier(HiddenWhileLoading()) }
}

private struct HiddenWhileLoading: ViewModifier {
    @Environment(\.redactionReasons) private var reasons
    func body(content: Content) -> some View { content.opacity(reasons.contains(.placeholder) ? 0 : 1) }
}
