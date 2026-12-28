import SwiftUI
import VendettaCore

struct GalleryView: View {
    let items: [GalleryItem]
    let layout: Flow
    @Environment(\.showCovers) private var showCovers
    @Environment(\.palette) private var palette
    @State private var viewed: ImageViewerItem?

    var body: some View {
        // parity: series.samples
        flow.reportsOpenSheet(while: viewed != nil).fullScreenCover(item: $viewed) { ImageViewer(images: items.compactMap(\.full), selected: $0.id) }
    }

    @ViewBuilder private var flow: some View {
        if layout == .rail {
            Sideways { LazyHStack(alignment: .top, spacing: Sizes.gap) { pictures.frame(width: Sizes.card * palette.style.cardScale) }.scrollTargetLayout() }.scrollTargetBehavior(.viewAligned)
        } else {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 140, maximum: 240), spacing: 12, alignment: .top)], spacing: 14) { pictures }.padding(.horizontal, Sizes.margin)
        }
    }

    private var pictures: some View {
        ForEach(items.withStableKeys { [$0.image, $0.caption] }) { row in
            let item = row.value
            Button { if let full = item.full { viewed = ImageViewerItem(id: full) } else { showCovers?() } } label: {
                VStack(spacing: 6) {
                    Cover(url: item.image)
                    if item.caption != nil || item.flag != nil {
                        HStack(spacing: 5) {
                            if let flag = item.flag.flatMap({ flagEmoji(country: $0) }) { Text(flag) }
                            if let caption = item.caption { Text(caption).foregroundStyle(palette.text).lineLimit(1) }
                        }
                        .font(.footnote.weight(.medium))
                    }
                }
            }
            .buttonStyle(PressStyle())
            .allowsHitTesting(item.full != nil || showCovers != nil)
            .accessibilityElement(children: .combine)
        }
    }
}
