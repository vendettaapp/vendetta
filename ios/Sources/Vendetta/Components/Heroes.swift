import SwiftUI
import VendettaCore

struct HeroCarousel: View {
    let items: [SeriesItem]
    let section: String
    @Environment(\.palette) private var palette

    var body: some View {
        Sideways {
            LazyHStack(spacing: 12) {
                ForEach(items, id: \.id) { item in
                    SeriesButton(item: item, section: section) {
                        ZStack(alignment: .bottomLeading) {
                            RemoteImage(item.cover, size: 420, isMature: item.mature)
                            LinearGradient(colors: [.clear, .black.opacity(0.85)], startPoint: .center, endPoint: .bottom).hiddenWhileLoading()
                            VStack(alignment: .leading, spacing: 4) {
                                Text(item.title).font(.title2.bold()).foregroundStyle(.white).lineLimit(2)
                                if let subtitle = item.subtitle {
                                    Text(subtitle).font(.subheadline).foregroundStyle(.white.opacity(0.8)).lineLimit(1)
                                }
                            }
                            .padding(16)
                        }
                        .frame(height: 260)
                        .clipShape(.rect(cornerRadius: palette.cornerRadius * 2, style: .continuous))
                        .modifier(ZoomSource(id: "\(section)/\(item.id)"))
                    }
                    .containerRelativeFrame(.horizontal)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
    }
}

/// From edge to edge, with where it is among them.
struct FullHero: View {
    let items: [SeriesItem]
    let section: String
    @State private var shown: String?
    @Environment(\.palette) private var palette

    var body: some View {
        Sideways(margin: 0) {
            LazyHStack(spacing: 0) {
                ForEach(items, id: \.id) { item in
                    SeriesButton(item: item, section: section) {
                        RemoteImage(item.cover, size: 520, isMature: item.mature)
                            .frame(height: 380)
                            .overlay {
                                LinearGradient(stops: [.init(color: .clear, location: 0.45), .init(color: palette.background.opacity(0.85), location: 0.8), .init(color: palette.background, location: 1)],
                                               startPoint: .top, endPoint: .bottom)
                            }
                            .overlay(alignment: .bottomLeading) {
                                VStack(alignment: .leading, spacing: 6) {
                                    HStack(spacing: 6) { ForEach(item.badges, id: \.text) { BadgeView(badge: $0) } }
                                    Text(item.title).font(.title.bold()).foregroundStyle(palette.text).lineLimit(2)
                                    if let line = item.note ?? item.subtitle { Text(line).font(.subheadline).foregroundStyle(palette.muted).lineLimit(1) }
                                }
                                .multilineTextAlignment(.leading)
                                .padding(.horizontal, Sizes.margin).padding(.bottom, 10).padding(.trailing, 56)
                            }
                            .modifier(ZoomSource(id: "\(section)/\(item.id)"))
                    }
                    .containerRelativeFrame(.horizontal)
                    .id(item.id)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.paging)
        .scrollPosition(id: $shown)
        .overlay(alignment: .bottomTrailing) {
            let place = (items.firstIndex { $0.id == shown } ?? 0) + 1
            Text("\(place) / \(items.count)").font(.caption.weight(.semibold).monospacedDigit()).foregroundStyle(.white)
                .padding(.horizontal, 9).padding(.vertical, 4).background(.black.opacity(0.6), in: palette.control)
                .hiddenWhileLoading().padding(Sizes.margin).allowsHitTesting(false).accessibilityHidden(true)
        }
    }
}

/// The one in the middle is what it is about.
struct FocusHero: View {
    let items: [SeriesItem]
    let section: String
    @State private var shown: String?
    @State private var width: CGFloat = 0
    @Environment(\.palette) private var palette
    private static let cover: CGFloat = 196

    var body: some View {
        let current = items.first { $0.id == shown } ?? items.first
        VStack(spacing: 12) {
            Sideways(margin: max((width - Self.cover) / 2, 0)) {
                LazyHStack(spacing: 4) {
                    ForEach(items, id: \.id) { item in
                        SeriesButton(item: item, section: section) {
                            Cover(url: item.cover, width: Self.cover, isMature: item.mature)
                                .overlay(alignment: .bottomLeading) { if palette.style.showsFacts { FactStrip(item: item).padding(8) } }
                                .modifier(ZoomSource(id: "\(section)/\(item.id)"))
                        }
                        .scrollTransition(.interactive, axis: .horizontal) { view, phase in
                            view.scaleEffect(phase.isIdentity ? 1 : 0.84).opacity(phase.isIdentity ? 1 : 0.55)
                        }
                        .id(item.id)
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.viewAligned)
            .scrollPosition(id: $shown, anchor: .center)
            .frame(height: Self.cover / palette.coverAspect)
            if let current {
                VStack(spacing: 3) {
                    Text(current.title).font(.headline).foregroundStyle(palette.text).lineLimit(1)
                    Text(current.note ?? current.subtitle ?? current.genres.prefix(3).joined(separator: " · ")).font(.footnote).foregroundStyle(palette.muted).lineLimit(1)
                }
                .padding(.horizontal, 32)
                .contentTransition(.opacity)
                .animation(.easeOut(duration: 0.2), value: current.id)
            }
        }
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
}

/// Whatever opens something, or stands there by itself.
struct ActionLink<Label: View>: View {
    let action: Action?
    @ViewBuilder let label: Label
    @Environment(\.perform) private var perform

    var body: some View {
        if let action { Button { perform(action) } label: { label }.buttonStyle(PressStyle()) } else { label }
    }
}
