import SwiftUI
import VendettaCore

/// Numbers about the series currently shown.
// parity: library.statistics
struct LibraryStatisticsSheet: View {
    let numbers: LibraryStatistics
    /// Shows just the series that a number is about.
    let open: (BreakdownCount) -> Void
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    LabeledContent(T.library.series, value: Texts.number(numbers.seriesCount))
                    LabeledContent(T.library.chaptersRead, value: Texts.number(numbers.readChapterCount))
                    LabeledContent(T.library.unreadInReading, value: Texts.number(numbers.unreadCount))
                    LabeledContent(T.library.averageScore, value: numbers.averageScore.map(score) ?? "–")
                    if let others = numbers.scoreComparison { LabeledContent(T.library.againstOthers, value: others.text) }
                    LabeledContent(T.library.scored, value: Texts.number(numbers.scoredCount))
                } footer: {
                    Text(Texts.joinSentences(T.library.statisticsText, numbers.isFiltered ? T.library.statisticsPartial : nil)).muted()
                }
                if let apart = numbers.scoreComparison?.series, !apart.isEmpty {
                    SwiftUI.Section(T.library.furthestFromOthers) {
                        ForEach(Array(apart.enumerated()), id: \.offset) { LabeledContent($1.title, value: $1.text) }
                    }
                }
                ForEach(numbers.breakdowns, id: \.title) { part in
                    SwiftUI.Section(part.title) {
                        ForEach(part.counts, id: \.name) { item in
                            BreakdownRow(name: item.name, value: Texts.number(item.count), share: Double(item.count) / Double(max(part.total, 1))) {
                                open(item)
                                dismiss()
                            }
                        }
                    }
                }
            }
            .monospacedDigit()
            .navigationTitle(T.library.statistics)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .opaqueSheet()
    }
}

/// One part of the whole, which opens its series.
struct BreakdownRow: View {
    let name: String
    let value: String
    /// From 0 to 1.
    let share: Double
    let open: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 6) {
                LabeledContent(name) {
                    HStack(spacing: 6) {
                        Text(value)
                        Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(palette.muted.opacity(0.6)).accessibilityHidden(true)
                    }
                }
                ProgressView(value: min(share, 1)).tint(palette.link).accessibilityHidden(true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}
