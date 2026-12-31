import SwiftUI
import VendettaCore

/// The chapters as small tiles with their numbers, so that a long series fits on a few screens.
// parity: chapters.grid
struct ChapterGrid: View {
    let model: ChapterListModel
    let listed: ChapterListModel.LoadedList

    /// The chapters below one volume title, or all of them.
    private struct Part: Identifiable {
        let heading: VolumeHeading?
        var rows: [ChapterListItem]
        var id: String { rows[0].id }
    }
    private var parts: [Part] {
        listed.content.items.reduce(into: []) { parts, row in
            if parts.isEmpty || row.volumeHeading != nil { parts.append(Part(heading: row.volumeHeading, rows: [row])) } else { parts[parts.count - 1].rows.append(row) }
        }
    }

    var body: some View {
        let (selection, downloads) = (model.selection, model.downloads)
        LazyVGrid(columns: [GridItem(.adaptive(minimum: listed.content.needsWideTiles ? 100 : 56), spacing: 8)], spacing: 8) {
            ForEach(parts) { part in
                if let heading = part.heading {
                    SwiftUI.Section { tiles(part, selection, downloads) } header: { VolumeRow(model: model, volume: heading, listed: listed).padding(.horizontal, -Sizes.margin) }
                } else {
                    tiles(part, selection, downloads)
                }
            }
        }
        .padding(.horizontal, Sizes.margin).padding(.vertical, 4)
    }

    private func tiles(_ part: Part, _ selection: ChapterSelection?, _ downloads: [String: DownloadState]) -> some View {
        ForEach(part.rows, id: \.id) { row in
            if let chapter = listed.chaptersById[row.id] {
                ChapterTile(chapter: chapter, row: row, isDownloaded: downloads[row.id] == .completed, isHighlighted: model.highlightedChapter == row.id, isSelected: selection.map { $0.ids.contains(row.id) }) {
                    if let selection { selection.toggle(row.id) } else { model.open(chapter) }
                }
                .contextMenu { ChapterMenu(model: model, chapter: chapter, row: row, listed: listed) }
            }
        }
    }
}

private struct ChapterTile: View {
    let chapter: Chapter
    let row: ChapterListItem
    let isDownloaded, isHighlighted: Bool
    /// Nil outside of selecting.
    let isSelected: Bool?
    let open: () -> Void
    @Environment(\.palette) private var palette

    /// The tile of the next chapter, or while selecting those that are.
    private var isFilled: Bool { isSelected ?? row.isNext }

    var body: some View {
        Button(action: open) {
            Text(row.tileLabel).font(.subheadline.weight(row.isRead ? .regular : .semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                .foregroundStyle(isFilled ? palette.onPrimary : row.isRead ? palette.muted : palette.text)
                .padding(.horizontal, 6).frame(maxWidth: .infinity, minHeight: 44)
                .background(isFilled ? palette.primary : palette.fill.opacity(row.isRead ? 0.35 : 1), in: palette.control)
                .overlay(alignment: .topTrailing) { marks }
                .overlay { if isHighlighted { palette.control.fill(palette.link.opacity(0.25)) } }
        }
        .buttonStyle(PressStyle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spokenText)
        .accessibilityAddTraits(isSelected == true ? [.isButton, .isSelected] : .isButton)
    }

    private var marks: some View {
        HStack(spacing: 2) {
            if row.isLocked { Image(systemName: "lock.fill") }
            if isDownloaded { Image(systemName: "arrow.down") }
            if row.isBookmarked { Image(systemName: "bookmark.fill").foregroundStyle(isFilled ? palette.onPrimary : palette.link) }
        }
        .font(.system(size: 8, weight: .bold)).foregroundStyle(isFilled ? palette.onPrimary : palette.muted)
        .padding(5)
    }
    private var spokenText: String {
        let marks = [(row.isNext, T.chapters.next), (row.isRead, T.chapters.isRead), (row.isLocked, T.chapters.isLocked), (isDownloaded, T.downloads.downloaded), (row.isBookmarked, T.chapters.bookmarked)]
        return ([chapter.name] + [row.subtitle, row.progressText].compactMap(\.self) + marks.filter(\.0).map(\.1)).joined(separator: ", ")
    }
}
