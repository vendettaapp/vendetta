import SwiftUI
import VendettaCore

struct StatStrip: View {
    let stats: [Stat]
    @Environment(\.palette) private var palette

    var body: some View {
        StatCells(count: stats.count, most: stats.count, line: 34) {
            ForEach(Array(stats.enumerated()), id: \.offset) { _, stat in
                VStack(spacing: 3) {
                    HStack(spacing: 4) {
                        if stat.icon == "star" { Image(systemName: "star.fill").font(.caption).foregroundStyle(palette.star) }
                        Text(stat.text).font(.headline.monospacedDigit()).foregroundStyle(palette.text)
                    }
                    ChangeMark(change: stat.change)
                    if let label = stat.label {
                        Text(label).font(.caption2).foregroundStyle(palette.muted)
                    }
                }
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .padding(.horizontal, 4)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.vertical, 12)
        .panel(palette)
        .padding(.horizontal, Sizes.margin)
    }
}

/// The same numbers in one quiet line.
struct StatRow: View {
    let stats: [Stat]
    @State private var isOpen = false
    @Environment(\.palette) private var palette

    var body: some View {
        // The same columns as the card with the user's own progress below.
        StatCells(count: stats.count) {
            ForEach(Array(stats.enumerated()), id: \.offset) { _, stat in
                if stat.scores != nil {
                    Button { isOpen = true } label: { cell(stat) }.buttonStyle(PressStyle()).accessibilityHint(T.series.showsHowItWasRated)
                } else {
                    cell(stat)
                }
            }
        }
        .padding(.horizontal, Sizes.margin)
        .reportsOpenSheet(while: isOpen)
        .sheet(isPresented: $isOpen) {
            if let scores = stats.lazy.compactMap(\.scores).first { ScoresSheet(scores: scores).environment(\.palette, palette) }
        }
    }

    private func cell(_ stat: Stat) -> some View {
        ValueCell(title: stat.label ?? "", opens: stat.scores != nil, height: 36) {
            HStack(spacing: 4) {
                if stat.icon == "star" { Image(systemName: "star.fill").font(.caption).foregroundStyle(palette.star) }
                Text(stat.text).foregroundStyle(palette.text).monospacedDigit()
                ChangeMark(change: stat.change)
            }
        }
    }
}

struct StatLine: View {
    let stats: [Stat]
    @Environment(\.palette) private var palette

    var body: some View {
        if !stats.isEmpty {
            LabelValueLayout(spacing: 12) {
                ForEach(Array(stats.enumerated()), id: \.offset) { _, stat in
                    HStack(spacing: 3) {
                        if let icon = symbol(stat.icon) {
                            Image(systemName: icon).foregroundStyle(stat.icon == "star" ? palette.star : palette.muted)
                        }
                        Text(stat.value).foregroundStyle(palette.muted).monospacedDigit()
                    }
                    .font(.caption)
                }
            }
            .lineLimit(1)
        }
    }
}
