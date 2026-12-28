import SwiftUI
import VendettaCore

/// Series, in whatever way they are listed.
struct SeriesView: View {
    let set: SeriesSet
    let section: String
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        if set.groups.isEmpty {
            list(set.library.map { app.library?.rail($0) ?? [] } ?? app.withoutHidden(set.items), in: section)
        } else {
            VStack(alignment: .leading, spacing: 20) {
                ForEach(Array(set.groups.enumerated()), id: \.offset) { index, group in
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(group.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
                            if let subtitle = group.subtitle { Text(subtitle).font(.footnote).foregroundStyle(palette.muted) }
                            VStack { Divider().overlay(palette.border) }
                        }
                        .padding(.horizontal, Sizes.margin)
                        list(app.withoutHidden(group.items), in: "\(section)\(index)")
                    }
                }
            }
        }
    }

    @ViewBuilder private func list(_ items: [SeriesItem], in section: String) -> some View {
        switch set.layout {
        case .rail: CoverRail(items: items, size: set.size, ranked: set.ranked, section: section)
        case .grid: CoverGrid(items: items, section: section)
        case .large: HeroCarousel(items: items, section: section)
        case .full: FullHero(items: items, section: section)
        case .focus: FocusHero(items: items, section: section)
        case .columns: RankedColumns(items: items, rows: Int(max(set.rows, 1)), section: section)
        case .compact, .rows, .ranking, .updates: SeriesList(items: items, layout: set.layout, hasDays: set.days, section: section)
        }
    }
}
