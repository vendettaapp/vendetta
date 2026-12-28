import SwiftUI
import VendettaCore

/// Reviews in full, or as cards next to each other that lead to their series.
struct ReviewList: View {
    let reviews: [Comment]
    let isRail: Bool
    let section: String
    @Environment(\.palette) private var palette

    var body: some View {
        if isRail {
            Sideways {
                LazyHStack(alignment: .top, spacing: 12) {
                    ForEach(reviews.withStableKeys(\.name)) { row in
                        let (index, review) = (row.index, row.value)
                        if let series = review.series {
                            SeriesButton(item: series, section: "\(section)\(index)") { card(review, series, index).frame(width: 310) }
                        } else {
                            full(review).frame(width: 310)
                        }
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.viewAligned)
        } else {
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(reviews.withStableKeys(\.name)) { row in
                    let (index, review) = (row.index, row.value)
                    if let series = review.series { SeriesButton(item: series, section: "\(section)\(index)") { card(review, series, index) } } else { full(review) }
                }
            }
            .padding(.horizontal, Sizes.margin)
        }
    }

    private func full(_ review: Comment) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            byline(review)
            if let title = review.title { Text(title).font(.subheadline.bold()).foregroundStyle(palette.text) }
            if !review.parts.isEmpty {
                FlowLayout(spacing: 10) {
                    ForEach(review.parts, id: \.label) { part in
                        HStack(spacing: 4) { Text(part.label).foregroundStyle(palette.muted); Text(part.value).fontWeight(.semibold).foregroundStyle(palette.text) }.accessibilityElement(children: .combine)
                    }
                }
                .font(.caption)
            }
            ExpandableText(text: review.text, limit: 8).padding(.horizontal, -16)
            VoteCounts(up: review.upvotes, down: review.downvotes, replies: review.replies)
        }
        .padding(palette.inset(14))
        .panel(palette)
    }

    private func byline(_ review: Comment) -> some View {
        HStack(spacing: 8) {
            RemoteImage(review.avatar, size: 28, icon: "person.fill").frame(width: 28, height: 28).clipShape(.circle)
            VStack(alignment: .leading, spacing: 0) {
                Text(review.author).font(.footnote.weight(.semibold)).foregroundStyle(palette.text).lineLimit(1)
                let facts = [review.createdAt.flatMap(Dates.age), review.status].compactMap(\.self)
                if !facts.isEmpty { Text(facts.joined(separator: " · ")).font(.caption2).foregroundStyle(palette.muted).lineLimit(1) }
            }
            Spacer(minLength: 0)
            if let opinion = review.opinion { OpinionTag(opinion: opinion, text: review.opinionText) }
            if let score = review.score {
                HStack(spacing: 3) {
                    Image(systemName: "star.fill").foregroundStyle(palette.star)
                    Text(score).foregroundStyle(palette.text)
                }
                .font(.footnote.weight(.semibold))
            }
        }
    }

    private func card(_ review: Comment, _ series: SeriesItem, _ index: Int) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Cover(url: series.cover, width: 78, isMature: series.mature).modifier(ZoomSource(id: "\(section)\(index)/\(series.id)"))
            VStack(alignment: .leading, spacing: 6) {
                Text(series.title).font(.subheadline.bold()).foregroundStyle(palette.text).lineLimit(1)
                byline(review)
                Text(Spoilers.short(review.text)).font(.caption).foregroundStyle(palette.muted).lineLimit(3)
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(palette.inset(12))
        .frame(minHeight: 128, alignment: .top)
        .panel(palette)
    }
}

struct OpinionTag: View {
    let opinion: Opinion
    let text: String?
    @Environment(\.palette) private var palette

    var body: some View {
        let color = switch opinion {
        case .positive: palette.colorNamed("positive") ?? .green
        case .neutral: palette.muted
        case .negative: palette.colorNamed("destructive") ?? .red
        }
        Label(text ?? Texts.observed(opinion.label()), systemImage: opinion == .positive ? "hand.thumbsup.fill" : opinion == .neutral ? "minus" : "hand.thumbsdown.fill")
            .labelStyle(.titleAndIcon).font(.caption2.weight(.semibold)).lineLimit(1).foregroundStyle(color)
            .padding(.horizontal, 7).padding(.vertical, 4).background(color.opacity(0.14), in: palette.control)
    }
}

/// How many agree, how many don't, and how many answered.
struct VoteCounts: View {
    let up, down, replies: UInt32?
    @Environment(\.palette) private var palette

    var body: some View {
        if up != nil || down != nil || replies != nil {
            HStack(spacing: 14) {
                part(up, "arrow.up", T.comments.agree)
                part(down, "arrow.down", T.comments.disagree)
                part(replies, "bubble", T.comments.answers)
            }
            .font(.caption.monospacedDigit()).foregroundStyle(palette.muted)
        }
    }

    @ViewBuilder private func part(_ count: UInt32?, _ symbol: String, _ meaning: (UInt32) -> String) -> some View {
        if let count {
            HStack(spacing: 3) { Image(systemName: symbol); Text(Texts.short(count)) }
                .accessibilityElement(children: .ignore).accessibilityLabel(meaning(count))
        }
    }
}
