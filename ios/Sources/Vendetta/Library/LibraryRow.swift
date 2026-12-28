import SwiftUI
import VendettaCore

// parity: library.tap
struct LibraryRow: View {
    let entry: LibraryEntry
    var isPinned = false
    var isSelected: Bool?
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    var body: some View {
        let tracking = entry.tracking
        HStack(spacing: 8) {
            SeriesButton(item: entry.item, section: "library", hasMenu: isSelected == nil, continuesOnTap: isSelected == nil && settings.options.libraryTap == .reading) {
                HStack(spacing: Sizes.gap) {
                    Cover(url: entry.item.cover, width: Sizes.cover, isMature: entry.item.mature)
                        .overlay(alignment: .bottomTrailing) { GenreSquares(genres: entry.item.genres, limit: 4) }
                        .modifier(SelectionMark(isOn: isSelected))
                        .modifier(ZoomSource(id: "library/\(entry.item.id)"))
                    VStack(alignment: .leading, spacing: Sizes.lines) {
                        Text(entry.item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lines(2)
                        LabelValueLayout(spacing: 8) {
                            Label(Texts.observed(tracking.status.label()), systemImage: tracking.status.symbol).foregroundStyle(tracking.status.color(palette))
                            if let value = tracking.score { Label(score(value), systemImage: "star.fill").foregroundStyle(palette.star) }
                            if isPinned { PinMark().foregroundStyle(palette.muted) }
                            if entry.isPending {
                                Image(systemName: "arrow.triangle.2.circlepath").foregroundStyle(palette.muted).accessibilityLabel(T.library.waitingToBeSent)
                            }
                        }
                        .labelStyle(TightLabel())
                        .font(.footnote)
                        .lines(1)
                        Text(progress).font(.caption).foregroundStyle(palette.muted).monospacedDigit()
                    }
                    Spacer(minLength: 0)
                }
                .multilineTextAlignment(.leading)
            }
            .accessibilityAddTraits(isSelected == true ? .isSelected : [])
        }
        .padding(Sizes.rowPadding)
    }

    private var progress: String {
        guard let latest = entry.item.chapter else { return entry.tracking.chapter.map { T.library.chapter(number: $0) } ?? T.library.notStarted }
        guard let read = entry.tracking.chapter else { return T.library.notStartedLatest(number: latest) }
        let unread = entry.unreadCount ?? 0
        return T.library.chapterOf(number: read, total: latest) + (unread > 0 ? " · " + T.library.unread(unread) : "")
    }
}

// parity: library.unread
struct LibraryCell: View {
    let entry: LibraryEntry
    var isPinned = false
    var isSelected: Bool?
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    var body: some View {
        let (mark, unread) = (settings.unreadMark, entry.unreadCount ?? 0)
        SeriesButton(item: entry.item, section: "library", hasMenu: isSelected == nil, continuesOnTap: isSelected == nil && settings.options.libraryTap == .reading) {
            SeriesCard(item: entry.item, caption: entry.tracking.chapter.map { T.library.chapterShort(chapter: $0) } ?? Texts.observed(entry.tracking.status.label()), zoom: "library/\(entry.item.id)") {
                Color.clear
                    .overlay(alignment: .topTrailing) {
                        HStack(spacing: 0) {
                            if isPinned {
                                PinMark().font(.system(size: 9)).foregroundStyle(palette.onPrimary).frame(width: 18, height: 18).background(palette.primary, in: .circle).padding(5)
                            }
                            switch mark {
                            case .number where unread > 0:
                                Text("\(unread)").font(.caption2.bold().monospacedDigit()).foregroundStyle(palette.onPrimary)
                                    .padding(.horizontal, 7).padding(.vertical, 3).background(palette.primary, in: palette.control).padding(5)
                                    .accessibilityLabel(T.library.unread(unread))
                            case .dot where unread > 0:
                                Circle().fill(palette.primary).frame(width: 12, height: 12).overlay { Circle().strokeBorder(.black.opacity(0.35), lineWidth: 0.5) }.padding(7)
                                    .accessibilityLabel(T.library.unread(unread))
                            default: EmptyView()
                            }
                        }
                    }
                    .overlay(alignment: palette.style.card == .onCover || palette.style.showsFacts || palette.style.showsScore ? .topLeading : .bottomTrailing) { GenreSquares(genres: entry.item.genres) }
                    // parity: library.progress
                    .overlay(alignment: .bottomLeading) {
                        if settings.options.showsProgress, let progress = entry.progress {
                            GeometryReader { space in
                                Rectangle().fill(.black.opacity(0.45)).overlay(alignment: .leading) { Rectangle().fill(entry.tracking.status.color(palette)).frame(width: space.size.width * progress) }
                            }
                            .frame(height: 4)
                            .clipShape(.rect(bottomLeadingRadius: palette.cornerRadius, bottomTrailingRadius: palette.cornerRadius, style: .continuous))
                            .accessibilityHidden(true)
                        }
                    }
                    .modifier(SelectionMark(isOn: isSelected))
            }
        }
        .accessibilityAddTraits(isSelected == true ? .isSelected : [])
    }
}

/// On series that stand before all others.
// parity: library.pin
private struct PinMark: View {
    var body: some View { Image(systemName: "pin.fill").accessibilityLabel(T.library.pinned) }
}
