import SwiftUI
import VendettaCore

/// What covers say about a series besides its facts.
struct SeriesMarks: View {
    let item: SeriesItem
    @Environment(\.palette) private var palette

    var body: some View {
        Color.clear
            .overlay(alignment: .topTrailing) { TrackedBadge(id: item.id) }
            .overlay(alignment: palette.style.card == .onCover || palette.style.showsFacts || palette.style.showsScore ? .topLeading : .bottomTrailing) { GenreSquares(genres: item.genres) }
            .overlay(alignment: palette.style.card == .onCover ? .topLeading : .bottomLeading) {
                if !item.badges.isEmpty, !(palette.style.showsFacts && item.kind != nil) {
                    HStack(spacing: 4) { ForEach(item.badges, id: \.text) { BadgeView(badge: $0) } }.padding(6)
                }
            }
    }
}

struct RankBadge: View {
    let rank: Int
    @Environment(\.palette) private var palette

    var body: some View {
        Text("\(rank)")
            .font(.caption.bold().monospacedDigit())
            .foregroundStyle(.white)
            .frame(minWidth: 24, minHeight: 24)
            .padding(.horizontal, rank > 99 ? 4 : 0)
            .background(palette.rank(rank).opacity(rank <= 3 ? 0.95 : 1),
                        in: .rect(topLeadingRadius: palette.cornerRadius, bottomTrailingRadius: palette.cornerRadius))
            .accessibilityLabel(T.lists.rank(rank: rank))
    }
}

/// How far something moved since last time.
struct ChangeMark: View {
    let change: Int32?
    @Environment(\.palette) private var palette

    var body: some View {
        if let change {
            HStack(spacing: 1) {
                if change == 0 { Text("–") } else {
                    Image(systemName: change > 0 ? "arrowtriangle.up.fill" : "arrowtriangle.down.fill").font(.system(size: 7))
                    Text("\(abs(change))")
                }
            }
            .font(.caption2.weight(.semibold).monospacedDigit())
            .foregroundStyle(change == 0 ? palette.muted : palette.named(change > 0 ? "positive" : "destructive") ?? palette.muted)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(change == 0 ? T.lists.unchanged : change > 0 ? T.lists.upBy(number: change) : T.lists.downBy(number: -change))
        }
    }
}

/// Marks covers of series that are already tracked.
// parity: page.marks
struct TrackedBadge: View {
    let id: String
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    var body: some View {
        if settings.marksTracked, let status = app.library?.entry(id)?.tracking.status {
            Image(systemName: status.symbol)
                .font(.caption2.bold())
                .foregroundStyle(.white)
                .frame(width: 24, height: 24)
                .background(.black.opacity(0.65), in: palette.style.controls == .capsule ? AnyShape(.circle) : palette.control)
                .padding(5)
                .accessibilityLabel(Texts.said(status.label()))
        }
    }
}

struct BadgeView: View {
    let badge: Badge
    @Environment(\.palette) private var palette

    var body: some View {
        let color = badge.accent.flatMap(palette.named) ?? palette.muted
        // Only the first letter: not every language writes all words with a capital.
        Text(badge.text.prefix(1).uppercased() + badge.text.dropFirst())
            .font(.caption2.weight(.bold))
            .foregroundStyle(color)
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .background(color.opacity(0.16), in: palette.control)
    }
}
