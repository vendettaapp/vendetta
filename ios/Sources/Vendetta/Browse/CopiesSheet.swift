import SwiftUI
import VendettaCore

/// A search result that several sources have.
struct SeriesCopies: Identifiable {
    let id: String
    let items: [SeriesItem]
}

/// The sources that have a series, to open it at one of them.
// parity: sources.copies
struct CopiesSheet: View {
    let copies: SeriesCopies
    let open: (SeriesItem) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) { SeriesList(items: copies.items, layout: .rows, section: "copies") }.padding(.top, 8)
            }
            .environment(\.perform, ActionHandler(open: { screen in
                guard case .series(let id, _, _) = screen, let item = copies.items.first(where: { $0.id == id }) else { return }
                dismiss()
                open(item)
            }))
            .environment(\.zoom, nil)
            .navigationTitle(T.everything.chooseASource)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } } }
        }
        .tint(palette.link)
        .modifier(UndoBar(bottom: 8))
        .opaqueSheet()
    }
}
