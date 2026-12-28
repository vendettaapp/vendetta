import SwiftUI
import VendettaCore

/// Chapters that are picked to change together.
@Observable
final class ChapterSelection {
    private(set) var ids: Set<String>
    /// Where a range starts.
    private(set) var anchor: String
    private let rows: [ChapterListItem]

    init(rows: [ChapterListItem], ids: [String]) { (self.rows, self.ids, anchor) = (rows, Set(ids), ids.last ?? "") }

    var selectedChapters: [ChapterListItem] { rows.filter { ids.contains($0.id) } }
    var isAll: Bool { ids.count == rows.count }

    func toggle(_ id: String) {
        if ids.remove(id) == nil { (_, anchor) = (ids.insert(id), id) }
    }
    /// Picks all of them, or none if they already were.
    func toggle(_ volume: VolumeHeading) {
        if ids.isSuperset(of: volume.chapterIds) { ids.subtract(volume.chapterIds) } else { ids.formUnion(volume.chapterIds) }
    }
    func toggleAll() { ids = isAll ? [] : Set(rows.map(\.id)) }
    func selectRange(to id: String) {
        guard let a = rows.firstIndex(where: { $0.id == anchor }), let b = rows.firstIndex(where: { $0.id == id }) else { return }
        ids.formUnion(rows[min(a, b)...max(a, b)].map(\.id))
        anchor = id
    }
}

/// What can be done with the chapters that are selected, at the bottom of the screen.
// parity: chapters.select
struct ChapterSelectionBar: View {
    let model: ChapterListModel
    let selection: ChapterSelection
    @Environment(\.palette) private var palette

    var body: some View {
        let selectedChapters = selection.selectedChapters
        let isMarked = !selectedChapters.isEmpty && selectedChapters.allSatisfy(\.isBookmarked)
        HStack(spacing: 0) {
            if !model.links.isEmpty { button(T.chapters.downloadIt, "arrow.down.circle", model.download).disabled(selectedChapters.isEmpty) }
            button(T.chapters.markAsRead, "checkmark", model.markRead).disabled(selectedChapters.allSatisfy(\.isRead))
            button(T.chapters.markAsUnread, "arrow.uturn.backward", model.markUnread).disabled(!selectedChapters.contains { $0.isRead || $0.hasHistory })
            button(isMarked ? T.chapters.removeBookmark : T.chapters.bookmark, isMarked ? "bookmark.slash" : "bookmark") { model.bookmark($0, !isMarked) }.disabled(selectedChapters.isEmpty)
        }
        .selectionBar(palette)
    }

    private func button(_ text: String, _ symbol: String, _ work: @escaping ([Chapter]) -> Void) -> some View {
        Button {
            withAnimation(.snappy) {
                work((model.chapters ?? []).filter { selection.ids.contains($0.id) })
                model.selection = nil
            }
        } label: { SelectionLabel(text, symbol) }
    }
}
