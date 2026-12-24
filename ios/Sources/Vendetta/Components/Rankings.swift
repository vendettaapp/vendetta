import SwiftUI
import VendettaCore

/// A few rows at a time.
struct RankedColumns: View {
    let items: [SeriesItem]
    let rows: Int
    let section: String
    @Environment(\.palette) private var palette

    var body: some View {
        let list = Array(items.enumerated())
        Sideways {
            LazyHStack(alignment: .top, spacing: 16) {
                ForEach(Array(stride(from: 0, to: list.count, by: rows)), id: \.self) { start in
                    VStack(spacing: Sizes.gap) {
                        ForEach(list[start..<min(start + rows, list.count)], id: \.element.id) { index, item in
                            SeriesButton(item: item, section: section) { SeriesRow(item: item, layout: .columns, rank: index + 1, section: section).contentShape(.rect) }
                        }
                    }
                    // The next column looks in.
                    .containerRelativeFrame(.horizontal) { width, _ in min(width - 40, 420) }
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
        .frame(minHeight: CGFloat(min(rows, items.count)) * (Sizes.cover / palette.coverAspect + Sizes.gap) - Sizes.gap, alignment: .top)
    }

}
