import SwiftUI
import VendettaCore

struct BannerRail: View {
    let items: [LinkRow]
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        Sideways {
            LazyHStack(spacing: 12) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    Button { perform(item.action) } label: {
                        ZStack(alignment: .bottomLeading) {
                            RemoteImage(item.image, size: 220, isMature: item.mature)
                            LinearGradient(colors: [.black.opacity(0.1), .black.opacity(0.85)], startPoint: .top, endPoint: .bottom).hiddenWhileLoading()
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title).font(.subheadline.bold()).foregroundStyle(.white).lineLimit(2)
                                if let subtitle = item.subtitle {
                                    Text(subtitle).font(.caption).foregroundStyle(.white.opacity(0.8))
                                }
                            }
                            .multilineTextAlignment(.leading)
                            .padding(12)
                        }
                        .frame(width: 210, height: 120)
                        .clipShape(.rect(cornerRadius: palette.cornerRadius, style: .continuous))
                    }
                    .buttonStyle(PressStyle())
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
    }
}

struct SlimBanners: View {
    let items: [LinkRow]
    @Environment(\.palette) private var palette

    var body: some View {
        Sideways {
            LazyHStack(spacing: 12) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    ActionLink(action: item.action) {
                        HStack(spacing: 12) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title).font(.subheadline.bold()).foregroundStyle(palette.text).lineLimit(1)
                                if let subtitle = item.subtitle { Text(subtitle).font(.caption).foregroundStyle(palette.muted).lineLimit(1) }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.leading, 14)
                            RemoteImage(item.image, size: 120, isMature: item.mature).frame(width: 104, height: 68).clipShape(Slanted(slant: 14))
                        }
                        .frame(height: 68)
                        .panel(palette)
                        .clipShape(palette.panel)
                    }
                    .containerRelativeFrame(.horizontal)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.viewAligned)
    }
}
