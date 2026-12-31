import SwiftUI
import VendettaCore

struct SeriesList: View {
    let items: [SeriesItem]
    private let layout: SeriesLayout
    private let hasDays: Bool
    let section: String
    @Environment(\.palette) private var palette
    @Environment(\.showsCovers) private var showsCovers

    init(items: [SeriesItem], layout: SeriesLayout, hasDays: Bool = false, section: String) {
        // Tall rows are for those that have something to say in them.
        let hasMore = layout != .rows || items.contains { $0.description != nil || !$0.tags.isEmpty }
        (self.items, self.layout, self.hasDays, self.section) = (items, hasMore ? layout : .compact, hasDays && layout == .updates, section)
    }

    var body: some View {
        if showsCovers {
            CoverGrid(items: Self.uniqueItems(items).map(shortCaption), section: section)
        } else {
            let days = hasDays ? items.map { $0.updatedAt.flatMap(Dates.date).map(Dates.day) } : []
            // The same series can be there with several releases.
            RowList(items: items, id: \.release, hasHeading: { hasDays && days[$0] != nil && ($0 == 0 || days[$0 - 1] != days[$0]) }) { index in
                DayHeading(day: days[index] ?? "").padding(.top, index == 0 ? 0 : 16).padding(.bottom, 4)
            } row: { index, line, item in
                let section = layout == .updates ? "\(section) \(index)" : section
                SeriesButton(item: item, section: section) {
                    SeriesRow(item: item, layout: layout, rank: index + 1, section: section, hidesAge: hasDays)
                        .padding(Sizes.rowPadding)
                        .striped(line, palette)
                }
                if !palette.style.isStriped { Divider().overlay(palette.border).padding(.leading, Sizes.text(layout == .rows ? Sizes.card : Sizes.cover)) }
            }
        }
    }

    /// Covers are of series, not of releases.
    private static func uniqueItems(_ items: [SeriesItem]) -> [SeriesItem] {
        var known: Set<String> = []
        return items.filter { known.insert($0.id).inserted }
    }
    /// Below a cover there is room for one line, so it says what the list is about.
    private func shortCaption(_ item: SeriesItem) -> SeriesItem {
        var item = item
        if let progress = item.progress {
            let line = [progress.status.map { Texts.observed($0.label()) }, progress.place].compactMap(\.self).joined(separator: " · ")
            item.caption = Caption(defaultText: line, besideFacts: line)
            return item
        }
        guard layout == .updates else { return item }
        let line = [item.chapter, item.updatedAt.flatMap(Dates.age)].compactMap(\.self).joined(separator: " · ")
        item.caption = Caption(defaultText: line, besideFacts: line)
        return item
    }
}

extension SeriesItem {
    /// What makes it another row in a list of updates.
    var release: String { [id, chapter ?? "", updatedAt ?? ""].joined(separator: " ") }
}

extension VendettaCore.Progress {
    /// "91 / 92", or only the latest chapter.
    var place: String? { chapter.map { chapter in total.map { "\(chapter) / \($0)" } ?? chapter } ?? total }
}

/// Where another user is with a series: "Reading 6 days ago".
private struct ProgressLine: View {
    let progress: VendettaCore.Progress
    @Environment(\.palette) private var palette

    var body: some View {
        LabelValueLayout {
            if let status = progress.status { Text(Texts.observed(status.label())).fontWeight(.semibold).foregroundStyle(status.color(palette)) }
            if let age = progress.updatedAt.flatMap(Dates.age) { Text(age).foregroundStyle(palette.muted) }
        }
        .font(.footnote)
        .lines(1)
    }
}

private struct ProgressNumbers: View {
    let progress: VendettaCore.Progress
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .trailing, spacing: Sizes.lines) {
            if let place = progress.place { Text(place).font(.footnote.weight(.semibold)).foregroundStyle(progress.chapter == nil ? palette.muted : palette.text) }
            if let score = progress.score {
                Label(score, systemImage: "star.fill").labelStyle(TightLabel()).font(.caption).foregroundStyle(palette.star).accessibilityLabel(T.lists.score(score: score))
            }
        }
        .monospacedDigit()
        .lineLimit(1)
        .fixedSize()
    }
}

struct SeriesRow: View {
    let item: SeriesItem
    let layout: SeriesLayout
    let rank: Int
    let section: String
    /// It stands above the rows of its day.
    var hidesAge = false
    @Environment(\.perform) private var perform
    @Environment(\.palette) private var palette
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let isRich = layout == .rows
        let width = isRich ? Sizes.card : Sizes.cover
        let height = width / palette.coverAspect
        HStack(alignment: isRich ? .top : .center, spacing: Sizes.gap) {
            if layout == .ranking {
                VStack(spacing: 2) {
                    Text("\(item.rank.map(Int.init) ?? rank)").font(.headline.monospacedDigit()).foregroundStyle(palette.muted)
                    ChangeMark(change: item.change)
                }
                .frame(minWidth: 26)
            }
            Cover(url: item.cover, width: width, isMature: item.mature)
                .overlay(alignment: .bottomTrailing) { GenreSquares(genres: item.genres, limit: isRich ? 6 : 4) }
                .overlay(alignment: .topTrailing) { TrackedBadge(id: item.id, isSmall: true) }
                .modifier(ZoomSource(id: "\(section)/\(item.id)"))
            if layout == .columns {
                VStack(spacing: 2) {
                    Text("\(rank)").font(.title2.weight(.heavy).monospacedDigit()).foregroundStyle(rank <= 3 ? palette.link : palette.text)
                    ChangeMark(change: item.change)
                }
                .frame(minWidth: 34)
            }
            VStack(alignment: .leading, spacing: Sizes.lines) {
                if let relation = item.relation {
                    Text(relation).font(.caption2.weight(.semibold)).foregroundStyle(palette.muted).padding(.horizontal, 6).padding(.vertical, 2)
                        .overlay { RoundedRectangle(cornerRadius: 4).strokeBorder(palette.border, lineWidth: 1) }
                }
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lines(2)
                    if isRich, let rank = item.rank {
                        Spacer(minLength: 0)
                        Text("#\(rank)").font(.caption.weight(.semibold).monospacedDigit()).foregroundStyle(palette.link)
                    }
                }
                if let original = item.originalTitle, layout != .updates, layout != .columns {
                    Text(original).font(.caption).foregroundStyle(palette.muted).lines(1)
                }
                if let progress = item.progress {
                    ProgressLine(progress: progress)
                    if let subtitle = item.subtitle { Text(subtitle).font(.caption).foregroundStyle(palette.muted).lines(1) }
                } else if layout == .updates {
                    updateRow
                } else if layout == .columns {
                    // The facts under it already say what it is.
                    if let line = item.note ?? (palette.style.showsFacts && !item.genres.isEmpty ? item.genres.prefix(3).joined(separator: " · ") : item.subtitle) { Text(line).font(.footnote).foregroundStyle(palette.muted).lines(1) }
                    if palette.style.showsFacts { FactStrip(item: item) } else { StatLine(stats: item.stats) }
                } else {
                    if let subtitle = item.note ?? item.subtitle {
                        // Such as why it is suggested, which names other series.
                        // parity: page.for-you
                        Text(subtitle).font(.footnote).foregroundStyle(palette.muted).lines(item.note == nil ? 1 : 2)
                    }
                    StatLine(stats: item.stats)
                }
                if let progress = item.progress, typeSize.isAccessibilitySize { ProgressNumbers(progress: progress) }
                if isRich {
                    if !item.tags.isEmpty {
                        Text(item.tags.joined(separator: " · ")).font(.caption).foregroundStyle(palette.link).lines(1)
                    }
                    if let text = item.description {
                        // Takes what is left, so that every row is as tall as its cover.
                        Text(Spoilers.withHiddenSpoilers(text)).font(.caption).foregroundStyle(palette.muted).lineLimit(5).layoutPriority(-1)
                    }
                }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, maxHeight: isRich && !typeSize.isAccessibilitySize ? height : nil, alignment: isRich ? .topLeading : .leading)
            if let progress = item.progress, !typeSize.isAccessibilitySize { ProgressNumbers(progress: progress) }
            // Unless a star says it already.
            if layout == .ranking, let score = item.score, !item.stats.contains(where: { $0.icon == "star" }) {
                Text(score).font(.footnote.weight(.semibold).monospacedDigit()).foregroundStyle(palette.text)
                    .padding(.horizontal, 7).padding(.vertical, 4).background(palette.fill, in: .rect(cornerRadius: min(palette.cornerRadius, 6)))
                    .accessibilityLabel(T.lists.score(score: score))
            }
        }
    }

    @ViewBuilder private var updateRow: some View {
        LabelValueLayout {
            if let chapter = item.chapter {
                Text(chapter).fontWeight(.semibold).foregroundStyle(palette.link)
            }
            ForEach(Array(item.by.prefix(2).enumerated()), id: \.offset) { _, group in
                // A button in a button is never pressed.
                let name = Text(group.text).foregroundStyle(palette.muted)
                if let action = group.action { name.contentShape(.rect).highPriorityGesture(TapGesture().onEnded { perform(action) }).accessibilityAction(named: group.text) { perform(action) } } else { name }
            }
            if !hidesAge, let age = item.updatedAt.flatMap(Dates.age) { Text(age).foregroundStyle(palette.muted) }
        }
        .font(.footnote)
        .lines(1)
        LabelValueLayout(spacing: 10) {
            if let subtitle = item.subtitle {
                Text(subtitle).font(.caption).foregroundStyle(palette.muted).lines(1)
            }
            StatLine(stats: item.stats)
        }
    }
}
