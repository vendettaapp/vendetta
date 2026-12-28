import SwiftUI
import VendettaCore

struct CollectionsView: View {
    let items: [VendettaCore.Collection]
    let layout: CollectionLayout

    var body: some View {
        switch layout {
        case .rail, .grid: cards
        case .list: LazyVStack(spacing: Sizes.gap) { ForEach(items.withStableKeys(\.name)) { CollectionRow(item: $0.value) } }.padding(.horizontal, Sizes.margin)
        case .tiles: CollectionTiles(items: items)
        }
    }

    @ViewBuilder private var cards: some View {
        let cards = ForEach(items.withStableKeys(\.name)) { CollectionCard(item: $0.value, width: layout == .rail ? 236 : nil) }
        if layout == .rail {
            Sideways { LazyHStack(alignment: .top, spacing: 12) { cards }.scrollTargetLayout() }.scrollTargetBehavior(.viewAligned)
        } else {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 158), spacing: 12, alignment: .top)], spacing: 12) { cards }.padding(.horizontal, Sizes.margin)
        }
    }
}

/// With its creator and description.
private struct CollectionRow: View {
    let item: VendettaCore.Collection
    private static let covers = 5
    @Environment(\.palette) private var palette

    var body: some View {
        ActionLink(action: item.action) {
            VStack(alignment: .leading, spacing: 10) {
                if let author = item.author {
                    HStack(spacing: 8) {
                        RemoteImage(item.avatar, size: 24, icon: "person.fill").frame(width: 24, height: 24).clipShape(.circle)
                        Text(author).font(.footnote.weight(.semibold)).foregroundStyle(palette.text)
                        if let age = item.createdAt.flatMap(Dates.age) { Text(age).font(.caption).foregroundStyle(palette.muted) }
                    }
                    .lineLimit(1)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(item.title).font(.headline).foregroundStyle(palette.text).lineLimit(2)
                    if let text = item.text ?? item.subtitle { Text(Spoilers.withHiddenSpoilers(text)).font(.subheadline).foregroundStyle(palette.muted).lineLimit(2) }
                }
                if !item.covers.isEmpty { HStack(spacing: 8) { ForEach(Array(item.covers.prefix(Self.covers).enumerated()), id: \.offset) { _, url in Cover(url: url, width: 52, isMature: item.mature) } } }
                HStack(spacing: 12) {
                    if let note = item.note { Text(note).font(.caption).foregroundStyle(palette.muted) }
                    StatLine(stats: item.stats)
                }
            }
            .multilineTextAlignment(.leading)
            .padding(palette.inset(14))
            .frame(maxWidth: .infinity, alignment: .leading)
            .panel(palette)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A few of its covers like a hand of cards.
private struct CollectionCard: View {
    let item: VendettaCore.Collection
    let width: CGFloat?
    @Environment(\.palette) private var palette

    var body: some View {
        ActionLink(action: item.action) {
            VStack(alignment: .leading, spacing: 8) {
                fan.frame(maxWidth: .infinity).frame(height: 148)
                    .overlay(alignment: .topTrailing) {
                        if let note = item.note {
                            Text(note).font(.caption2.weight(.bold)).foregroundStyle(.white).padding(.horizontal, 7).padding(.vertical, 4)
                                .background(.black.opacity(0.72), in: palette.control).padding(8)
                        }
                    }
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2, reservesSpace: width == nil)
                    if let subtitle = item.subtitle { Text(subtitle).font(.caption).foregroundStyle(palette.muted).lineLimit(1) }
                }
                .multilineTextAlignment(.leading)
                .padding(.horizontal, 12).padding(.bottom, 12)
            }
            .frame(width: width, alignment: .leading)
            .frame(maxWidth: width == nil ? .infinity : nil)
            .background { if palette.style.panel == .plain { palette.panel.fill(palette.card) } }
            .panel(palette)
            .clipShape(palette.panel)
        }
        .accessibilityElement(children: .combine)
    }

    private var fan: some View {
        let covers = Array(item.covers.prefix(3))
        return ZStack {
            // The first is in front, in the middle.
            ForEach(Array(covers.enumerated()).reversed(), id: \.offset) { index, url in
                let side: CGFloat = index == 0 ? 0 : index == 1 ? -1 : 1
                Cover(url: url, width: 78, isMature: item.mature)
                    .shadow(color: .black.opacity(0.35), radius: 4, y: 2)
                    .scaleEffect(index == 0 ? 1.06 : 0.94)
                    .rotationEffect(.degrees(side * 11), anchor: .bottom)
                    .offset(x: side * 36, y: index == 0 ? 14 : 18)
            }
        }
    }
}

/// As wide as the page, for a few things to browse by.
private struct CollectionTiles: View {
    let items: [VendettaCore.Collection]
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(spacing: 12) {
            ForEach(items.withStableKeys(\.name)) { row in
                let item = row.value
                ActionLink(action: item.action) { if palette.style.tiles == .slanted { slanted(item) } else { boxed(item) } }
                    .accessibilityElement(children: .combine)
            }
        }
        .padding(.horizontal, Sizes.margin)
    }

    /// A box like the others on the page, with its covers one behind the other.
    private func boxed(_ item: VendettaCore.Collection) -> some View {
        HStack(spacing: Sizes.gap) {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(item.title).font(.headline).foregroundStyle(palette.text).lineLimit(2)
                if let subtitle = item.subtitle { Text(subtitle).font(.footnote).foregroundStyle(palette.muted).lineLimit(1) }
                if let note = item.note { Text(note).font(.caption.monospacedDigit()).foregroundStyle(palette.muted).lineLimit(1) }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: -22) {
                ForEach(Array(item.covers.prefix(4).enumerated()), id: \.offset) { index, url in
                    Cover(url: url, width: 56, isMature: item.mature).shadow(color: .black.opacity(0.3), radius: 3, x: -1).zIndex(Double(-index))
                }
            }
            .accessibilityHidden(true)
            Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(palette.muted)
        }
        .padding(12)
        .background { if palette.style.panel == .plain { palette.panel.fill(palette.card) } }
        .panel(palette)
        .contentShape(.rect)
    }

    private func slanted(_ item: VendettaCore.Collection) -> some View {
        GeometryReader { space in strips(item, in: space.size) }
            .frame(height: 112)
            .overlay { LinearGradient(colors: [.black.opacity(0.9), .black.opacity(0.55), .black.opacity(0.1)], startPoint: .leading, endPoint: .trailing).hiddenWhileLoading() }
            .overlay(alignment: .leading) {
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(item.title.uppercased()).font(.title2.weight(.heavy))
                        Image(systemName: "chevron.right").font(.headline.weight(.heavy)).hiddenWhileLoading()
                    }
                    if let subtitle = item.subtitle { Text(subtitle).font(.footnote.weight(.medium)).opacity(0.8) }
                }
                .foregroundStyle(.white)
                .padding(.leading, 16)
            }
            .overlay(alignment: .bottomTrailing) {
                if let note = item.note {
                    Text(note).font(.caption2.weight(.bold)).foregroundStyle(.white).padding(.horizontal, 7).padding(.vertical, 4)
                        .background(.black.opacity(0.72), in: palette.control).padding(8)
                }
            }
            .clipShape(palette.panel)
            .overlay { if palette.style.isOutlined { palette.panel.strokeBorder(palette.border, lineWidth: 1) } }
    }

    private func strips(_ item: VendettaCore.Collection, in size: CGSize) -> some View {
        let covers = item.covers
        let slant: CGFloat = 22
        let width = (size.width + slant) / CGFloat(max(covers.count, 1))
        return ZStack(alignment: .topLeading) {
            palette.fill
            ForEach(Array(covers.enumerated()), id: \.offset) { index, url in
                RemoteImage(url, size: 160, isMature: item.mature)
                    .frame(width: width + slant - 2, height: size.height)
                    .clipShape(Slanted(slant: slant))
                    .offset(x: CGFloat(index) * width - slant)
            }
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .clipped()
    }
}
