import SwiftUI
import VendettaCore

/// Series to drag into an order of the user's own.
// parity: library.own-order
struct ReorderSheet: View {
    let library: LibraryModel
    /// The shelf shows them from the last to the first.
    let isReversed: Bool
    @State var series: [SeriesItem]
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                ForEach(series) { item in
                    HStack(spacing: Sizes.gap) {
                        Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                        Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    }
                }
                .onMove { from, to in
                    series.move(fromOffsets: from, toOffset: to)
                    let ids = series.map(\.id)
                    library.reorderSeries(isReversed ? ids.reversed() : ids)
                }
            }
            .environment(\.editMode, .constant(.active))
            .navigationTitle(Texts.observed(LibrarySort.manual.label()))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .opaqueSheet()
    }
}
