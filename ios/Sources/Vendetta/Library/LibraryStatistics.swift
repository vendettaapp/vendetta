import SwiftUI
import VendettaCore

/// Numbers about the series currently shown.
// parity: library.statistics
struct StatisticsScreen: View {
    let numbers: LibraryStatistics
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    LabeledContent(T.library.series, value: Texts.number(numbers.series))
                    LabeledContent(T.library.chaptersRead, value: Texts.number(numbers.chaptersRead))
                    LabeledContent(T.library.unreadInReading, value: Texts.number(numbers.unread))
                    LabeledContent(T.library.averageScore, value: numbers.averageScore.map(score) ?? "–")
                    LabeledContent(T.library.scored, value: Texts.number(numbers.scored))
                } footer: {
                    Text(Texts.sentences(T.library.statisticsText, numbers.isPartial ? T.library.statisticsPartial : nil))
                }
                ForEach(numbers.breakdowns, id: \.title) { part in
                    SwiftUI.Section(part.title) {
                        ForEach(part.counts, id: \.name) { item in
                            VStack(alignment: .leading, spacing: 6) {
                                LabeledContent(item.name, value: Texts.number(item.count))
                                ProgressView(value: Double(item.count), total: Double(part.total)).tint(palette.link).accessibilityHidden(true)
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
        .solidSheet()
    }
}
