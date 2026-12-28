import SwiftUI
import VendettaCore

/// What several sites think, by their icons.
// parity: series.ratings
struct RatingsRow: View {
    let items: [Stat]
    @State private var open: Stat?
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        FlowLayout(spacing: 11) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                Button {
                    if item.scores != nil { open = item } else if let action = item.action { perform(action) }
                } label: {
                    HStack(spacing: 5) {
                        if let icon = symbol(item.icon) { Image(systemName: icon).font(.footnote).foregroundStyle(palette.star) } else { SiteIcon(image: item.image, flag: nil, isUnknown: .constant(false)) }
                        Text(item.text).font(.subheadline.weight(.semibold).monospacedDigit()).foregroundStyle(palette.text)
                    }
                    .frame(minHeight: 30)
                    .contentShape(.rect)
                }
                .buttonStyle(PressStyle())
                .disabled(item.scores == nil && item.action == nil)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel([item.label, item.text].compactMap(\.self).joined(separator: ", "))
            }
        }
        .padding(.horizontal, Sizes.margin)
        .reportsOpenSheet(while: open != nil)
        .sheet(isPresented: Binding(get: { open != nil }, set: { if !$0 { open = nil } })) {
            if let scores = open?.scores { ScoresSheet(scores: scores).environment(\.palette, palette) }
        }
    }
}

/// How often each score was given.
// parity: series.scores, series.hidden-ratings
struct ScoresSheet: View {
    let scores: Scores
    @State private var height: CGFloat = 480
    @Environment(\.palette) private var palette

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: "star.fill").font(.title2).foregroundStyle(palette.star)
                    Text(scores.main).font(.largeTitle.bold().monospacedDigit()).foregroundStyle(palette.text)
                    Spacer()
                    VStack(alignment: .trailing, spacing: 2) {
                        // Some only know the average.
                        if scores.total() > 0 { Text(T.counts.ratings(scores.total())) }
                        if let average = scores.average { Text(T.series.average(score: average)) }
                    }
                    .font(.subheadline).foregroundStyle(palette.muted)
                }
                .accessibilityElement(children: .combine)
                Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 10) {
                    ForEach(scores.lines(), id: \.label) { line in
                        GridRow {
                            Text(line.label).fontWeight(.semibold).foregroundStyle(palette.text).gridColumnAlignment(.trailing)
                            GeometryReader { space in
                                Capsule().fill(palette.star).frame(width: max(space.size.width * line.length, 3))
                            }
                            .frame(height: 10)
                            Text(line.share.formatted(.percent.precision(.fractionLength(0)).locale(Texts.locale))).foregroundStyle(palette.text).gridColumnAlignment(.trailing)
                            Text(Texts.short(line.count)).foregroundStyle(palette.muted).gridColumnAlignment(.trailing)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                .font(.footnote.monospacedDigit())
                if let note = scores.note { Text(note).font(.caption).foregroundStyle(palette.muted) }
            }
            .padding(.horizontal, 24).padding(.vertical, 28)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .opaqueSheet([.height(height)])
        .presentationDragIndicator(.visible)
    }
}
