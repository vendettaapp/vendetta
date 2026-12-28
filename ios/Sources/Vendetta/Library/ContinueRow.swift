import SwiftUI
import VendettaCore

/// What the user is in the middle of, in one row above the library to go on with.
// parity: library.continue, library.set-aside
struct ContinueRow: View {
    /// Each with a line about where.
    let items: [SeriesItem]
    @ScaledMetric private var width = 236.0
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ListHeading(title: T.lists.continueReading)
            Sideways {
                LazyHStack(alignment: .top, spacing: Sizes.gap) {
                    ForEach(items, id: \.id) { item in
                        SeriesButton(item: item, section: "continue", continuesOnTap: true) {
                            HStack(spacing: Sizes.gap) {
                                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature).modifier(ZoomSource(id: "continue/\(item.id)"))
                                VStack(alignment: .leading, spacing: Sizes.lines) {
                                    Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2)
                                    if let line = item.subtitle { Text(line).font(.footnote).foregroundStyle(palette.muted).lineLimit(2) }
                                }
                                .multilineTextAlignment(.leading)
                                Spacer(minLength: 0)
                            }
                            .padding(palette.inset(8))
                            .frame(width: min(width, 320))
                            // The rows of the library below look the same otherwise.
                            .panel(palette)
                            .contentShape(.rect)
                        }
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.viewAligned)
        }
        .environment(\.isInContinueRow, true)
    }
}
