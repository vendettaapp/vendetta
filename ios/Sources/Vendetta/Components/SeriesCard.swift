import SwiftUI
import VendettaCore

/// A series as a cover with its title, wherever there are several next to each other. The style says what goes where.
struct SeriesCard<Marks: View>: View {
    let item: SeriesItem
    /// Instead of what the item says, below the title.
    var caption: String?
    /// Nil fills the column of a grid, where the user can leave titles out.
    var width: CGFloat?
    var rank: Int?
    /// Where it grows from when it opens.
    let zoom: String
    /// On top of the cover.
    @ViewBuilder let marks: Marks
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    var body: some View {
        switch palette.style.card {
        case .below:
            rankedCover {
                VStack(alignment: .leading, spacing: 6) {
                    note(isBox: false)
                    cover(isBare: false).modifier(ZoomSource(id: zoom))
                    text
                }
            }
        case .boxed:
            rankedCover {
                let shape = RoundedRectangle(cornerRadius: palette.cornerRadius, style: .continuous)
                VStack(alignment: .leading, spacing: 0) {
                    note(isBox: true)
                    cover(isBare: true)
                    text.padding(.horizontal, 9).padding(.vertical, hasText ? 8 : 0).frame(maxWidth: .infinity, alignment: .leading)
                }
                .background(palette.card)
                .clipShape(shape)
                .overlay { shape.strokeBorder(palette.style.isOutlined ? palette.border : .clear, lineWidth: 1) }
                .modifier(ZoomSource(id: zoom))
            }
        case .onCover:
            rankedCover {
                cover(isBare: false)
                    .overlay(alignment: .bottomLeading) {
                        if hasText {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title).font(.footnote.weight(.bold)).foregroundStyle(.white).lineLimit(2)
                                if let line { Text(line).font(.caption2.weight(.medium)).foregroundStyle(.white.opacity(0.8)).lineLimit(noteLines) }
                            }
                            .multilineTextAlignment(.leading)
                            .padding(9)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(alignment: .bottom) { LinearGradient(colors: [.clear, .black.opacity(0.85)], startPoint: .top, endPoint: .bottom).hiddenWhileLoading().padding(.top, -36) }
                            .clipShape(.rect(bottomLeadingRadius: palette.cornerRadius, bottomTrailingRadius: palette.cornerRadius, style: .continuous))
                        }
                    }
                    .modifier(ZoomSource(id: zoom))
            }
        }
    }

    private var hasText: Bool { width != nil || settings.titlesBelowCovers }
    /// The note stands above the cover where facts are on it.
    private var line: String? { caption ?? (palette.style.showsFacts ? item.caption.besideFacts : item.caption.defaultText) }

    private var noteLines: Int { caption == nil && item.note != nil ? 2 : 1 }

    @ViewBuilder private var text: some View {
        if hasText {
            // In a row, all boxes are as high as each other.
            CoverText(title: item.title, subtitle: line, subtitleLines: noteLines, isEven: width != nil || palette.style.card == .boxed)
        } else {
            Color.clear.frame(height: 0).accessibilityElement().accessibilityLabel(item.title)
        }
    }
    @ViewBuilder private func note(isBox: Bool) -> some View {
        if palette.style.showsFacts, item.kind != nil, let note = item.note {
            Text(note).font(.caption2.weight(.semibold)).foregroundStyle(palette.muted).lineLimit(noteLines).multilineTextAlignment(.center)
                .padding(.vertical, isBox ? 6 : 0).frame(maxWidth: .infinity)
        }
    }

    private func cover(isBare: Bool) -> some View {
        Cover(url: item.cover, width: width, isUnclipped: isBare, isMature: item.mature)
            .overlay(alignment: .bottomLeading) { if palette.style.showsFacts { FactStrip(item: item).hiddenWhileLoading().padding(6) } }
            .overlay(alignment: .bottomTrailing) {
                if palette.style.showsScore, let score = item.score {
                    HStack(spacing: 2) { Image(systemName: "star.fill").font(.system(size: 8)); Text(score).monospacedDigit() }
                        .font(.caption2.weight(.semibold)).foregroundStyle(.white).padding(.horizontal, 6).frame(height: 20)
                        .background(.black.opacity(0.55), in: .capsule).padding(4)
                        .accessibilityElement(children: .ignore).accessibilityLabel(T.lists.score(score: score))
                }
            }
            .overlay { marks }
            .overlay(alignment: .topLeading) { if let rank, palette.style.rank == .corner { RankBadge(rank: rank) } }
    }

    /// Large numbers stand behind the cover.
    @ViewBuilder private func rankedCover(@ViewBuilder _ card: () -> some View) -> some View {
        if let rank, palette.style.rank == .large {
            HStack(alignment: .bottom, spacing: -10) {
                Text("\(rank)").font(.system(size: 76, weight: .black, design: .rounded)).monospacedDigit().tracking(-6)
                    .foregroundStyle(rank <= 3 ? palette.rank(rank) : palette.muted.opacity(0.55)).fixedSize().offset(y: 12)
                    .accessibilityLabel(T.lists.rank(rank: rank))
                card().shadow(color: palette.background, radius: 3, x: -2)
            }
            .fixedSize(horizontal: true, vertical: false)
        } else {
            card()
        }
    }
}

/// Type, status and score in one slanted strip.
struct FactStrip: View {
    let item: SeriesItem
    @Environment(\.palette) private var palette

    var body: some View {
        if item.kind != nil || item.score != nil || item.status != nil {
            // The type goes first where there is no room.
            ViewThatFits(in: .horizontal) {
                strip(icon: true, kind: true)
                strip(icon: false, kind: true)
                strip(icon: false, kind: false)
            }
            .font(.caption2.weight(.bold))
            .foregroundStyle(.white)
            .dynamicTypeSize(...DynamicTypeSize.xLarge)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel([item.kind, item.status?.label(), item.score.map { T.lists.score(score: $0) }].compactMap(\.self).joined(separator: ", "))
        }
    }

    private func strip(icon: Bool, kind: Bool) -> some View {
        HStack(spacing: 0) {
            if kind, let text = item.kind {
                HStack(spacing: 3) {
                    if icon { Image(systemName: "book") }
                    Text(text)
                }
                .padding(.horizontal, 7)
            }
            if let status = item.status {
                Image(systemName: status.symbol).font(.system(size: 9, weight: .black))
                    .frame(width: 26, height: 20)
                    .background { Slanted(slant: 6).fill(Color(hex: status.color()) ?? .gray) }
            }
            if let score = item.score {
                HStack(spacing: 2) {
                    if icon || !kind { Image(systemName: "scalemass").font(.system(size: 9, weight: .bold)) }
                    Text(score).monospacedDigit()
                }
                .padding(.horizontal, 6)
            }
        }
        .fixedSize()
        .frame(height: 20)
        .background(.black.opacity(0.78))
        .clipShape(.rect(cornerRadius: min(palette.cornerRadius, 6), style: .continuous))
    }
}
