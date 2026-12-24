import SwiftUI
import VendettaCore

struct StatStrip: View {
    let stats: [Stat]
    @Environment(\.palette) private var palette

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            ForEach(Array(stats.enumerated()), id: \.offset) { index, stat in
                if index > 0 { Rectangle().fill(palette.border).frame(width: 1, height: 34) }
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
                .frame(maxWidth: .infinity)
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
        VStack(spacing: 12) {
            ForEach(Array(stride(from: 0, to: stats.count, by: 4)), id: \.self) { start in
                HStack(spacing: 0) {
                    ForEach(start..<min(start + 4, stats.count), id: \.self) { index in
                        if index > start { Divider().frame(height: 28) }
                        if stats[index].scores != nil {
                            Button { isOpen = true } label: { cell(stats[index]) }.buttonStyle(PressStyle()).accessibilityHint(T.series.showsHowItWasRated)
                        } else {
                            cell(stats[index])
                        }
                    }
                }
            }
        }
        .padding(.horizontal, Sizes.margin)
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
            HStack(spacing: 12) {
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
