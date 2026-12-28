import SwiftUI
import VendettaCore

struct CoverRail: View {
    let items: [SeriesItem]
    let size: CoverSize
    let ranked: Bool
    let section: String
    @ScaledMetric private var scale = 1.0
    @Environment(\.palette) private var palette

    var body: some View {
        let base: CGFloat = switch size { case .small: 100; case .medium: Sizes.card; case .large: 160 }
        let scale = min(max(scale, 1), 1.6)
        let width = base * palette.style.cardScale * scale
        let text: CGFloat = palette.style.card == .boxed ? 70 : 62
        Sideways {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                    CoverCard(item: item, width: width, rank: ranked ? index + 1 : nil, section: section)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
        // Room for two-line titles, so the page doesn't jump while the rail scrolls.
        .frame(minHeight: palette.style.card == .onCover ? nil : width / palette.coverAspect + text * scale, alignment: .top)
    }
}

/// Covers side by side, as many as the user wants.
struct SeriesGrid<Content: View>: View {
    @ViewBuilder let content: Content
    private var columns: Int {
        let (upright, sideways) = (Int(settings.columns), Int(settings.landscapeColumns))
        guard height == .compact else { return upright }
        // A phone on its side has room for twice as many.
        return sideways == 0 ? upright * 2 : sideways
    }
    @ScaledMetric private var scale = 1.0
    @Environment(AppSettings.self) private var settings
    @Environment(\.verticalSizeClass) private var height
    @Environment(\.palette) private var palette

    var body: some View {
        // Titles need wider covers when text is large.
        let size = palette.style.cardScale * min(max(scale, 1), 1.6)
        let item = columns == 0 ? GridItem(.adaptive(minimum: Sizes.gridMinimum * size, maximum: 160 * size), spacing: 12, alignment: .top) : GridItem(.flexible(), spacing: 12, alignment: .top)
        LazyVGrid(columns: Array(repeating: item, count: max(columns, 1)), alignment: .leading, spacing: 18) { content }
            .padding(.horizontal, Sizes.margin)
    }
}

/// How many covers stand next to each other, the same everywhere.
struct GridColumns: View {
    @Environment(AppSettings.self) private var settings

    var body: some View {
        @Bindable var settings = settings
        Picker(T.lists.columns, systemImage: "rectangle.split.3x1", selection: $settings.options.columns) {
            Text(T.lists.automatic).tag(UInt32(0))
            ForEach(2..<7, id: \.self) { Text("\($0)").tag(UInt32($0)) }
        }
    }
}

struct CoverGrid: View {
    let items: [SeriesItem]
    let section: String

    var body: some View {
        SeriesGrid {
            ForEach(items, id: \.id) { item in
                SeriesButton(item: item, section: section) {
                    SeriesCard(item: item, zoom: "\(section)/\(item.id)") { SeriesMarks(item: item) }
                }
            }
        }
    }
}

/// A series in a rail.
struct CoverCard: View {
    let item: SeriesItem
    let width: CGFloat
    var rank: Int?
    let section: String
    @Environment(\.palette) private var palette

    var body: some View {
        SeriesButton(item: item, section: section) {
            SeriesCard(item: item, width: width, rank: rank, zoom: "\(section)/\(item.id)") { SeriesMarks(item: item) }
                .frame(width: palette.style.rank == .large && rank != nil ? nil : width, alignment: .topLeading)
                // A rail is as high as its first card at first. A longer title must not make its cover smaller.
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
