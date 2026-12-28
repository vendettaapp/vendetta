import SwiftUI
import VendettaCore

/// Places to go to.
struct LinksView: View {
    let set: LinkSet

    var body: some View {
        let links = set.groups.flatMap(\.links)
        switch set.layout {
        case .list: LinkList(groups: set.groups)
        case .cards: BannerRail(items: links)
        case .slim: SlimBanners(items: links)
        case .articles: ArticleList(items: links)
        }
    }
}

private struct LinkList: View {
    let groups: [LinkGroup]
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            ForEach(Array(groups.enumerated()), id: \.offset) { _, group in
                VStack(alignment: .leading, spacing: 8) {
                    if let title = group.title { Text(title).font(.footnote.weight(.semibold)).foregroundStyle(palette.muted) }
                    VStack(spacing: 0) {
                        ForEach(Array(group.links.enumerated()), id: \.offset) { index, link in
                            if index > 0 { Divider().overlay(palette.border).padding(.leading, palette.inset(14).leading + (link.icon == nil ? 0 : 36)) }
                            ActionLink(action: link.action) { row(link) }
                        }
                    }
                    .panel(palette)
                }
            }
        }
        .padding(.horizontal, Sizes.margin)
    }

    private func row(_ link: LinkRow) -> some View {
        HStack(spacing: 12) {
            if let icon = symbol(link.icon) { Image(systemName: icon).foregroundStyle(palette.link).frame(width: 24) }
            VStack(alignment: .leading, spacing: 1) {
                Text(link.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
                if let subtitle = link.subtitle { Text(subtitle).font(.caption).foregroundStyle(palette.muted) }
            }
            .multilineTextAlignment(.leading)
            Spacer(minLength: 0)
            if let note = link.note { Text(note).font(.footnote.monospacedDigit()).foregroundStyle(palette.muted) }
            Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(palette.muted)
        }
        .padding(.horizontal, palette.inset(14).leading)
        .frame(minHeight: 52)
        .contentShape(.rect)
    }
}

private struct ArticleList: View {
    let items: [LinkRow]
    @Environment(\.palette) private var palette

    var body: some View {
        LazyVStack(spacing: Sizes.gap) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                ActionLink(action: item.action) {
                    HStack(alignment: .top, spacing: Sizes.gap) {
                        VStack(alignment: .leading, spacing: Sizes.lines) {
                            Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(3)
                            if let text = item.text { Text(text).font(.footnote).foregroundStyle(palette.muted).lineLimit(2) }
                            Text([item.source, item.createdAt.flatMap(Dates.age)].compactMap(\.self).joined(separator: " · ")).font(.caption).foregroundStyle(palette.muted).lineLimit(1)
                        }
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        if item.image != nil {
                            RemoteImage(item.image, size: 100, isMature: item.mature).frame(width: 68, height: 68).clipShape(.rect(cornerRadius: palette.cornerRadius, style: .continuous))
                        }
                    }
                    .padding(palette.inset(12))
                    .panel(palette)
                    .contentShape(.rect)
                }
            }
        }
        .padding(.horizontal, Sizes.margin)
    }
}
