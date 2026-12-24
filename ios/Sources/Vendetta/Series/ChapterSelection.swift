import SwiftUI
import VendettaCore

/// Chapters that are picked to change together. The list fills it, and the screen around it shows what can be done.
// parity: chapters.select
@Observable
final class ChapterSelection {
    enum Action { case download, read, unread, bookmark, removeBookmark }

    private(set) var isOn = false
    /// There is a source to download from.
    private(set) var downloads = false
    private(set) var ids: Set<String> = []
    /// Where a range starts.
    private(set) var last: String?
    @ObservationIgnored private var rows: [ListedChapter] = []
    @ObservationIgnored private var act: (Action, [String]) -> Void = { _, _ in }

    var picked: [ListedChapter] { rows.filter { ids.contains($0.id) } }
    var isAll: Bool { ids.count == rows.count }

    func start(with id: String, rows: [ListedChapter], downloads: Bool, act: @escaping (Action, [String]) -> Void) {
        self.downloads = downloads
        (isOn, ids, last, self.rows, self.act) = (true, [id], id, rows, act)
    }
    func end() { if isOn { (isOn, ids, last, rows, act) = (false, [], nil, [], { _, _ in }) } }
    func toggle(_ id: String) {
        if ids.remove(id) == nil { (_, last) = (ids.insert(id), id) }
    }
    func toggleAll() { ids = isAll ? [] : Set(rows.map(\.id)) }
    func extend(to id: String) {
        guard let a = rows.firstIndex(where: { $0.id == last }), let b = rows.firstIndex(where: { $0.id == id }) else { return }
        ids.formUnion(rows[min(a, b)...max(a, b)].map(\.id))
        last = id
    }
    func perform(_ action: Action) {
        act(action, picked.map(\.id))
        end()
    }
}

struct ChapterSelectionBar: View {
    let selection: ChapterSelection
    @Environment(\.palette) private var palette

    var body: some View {
        let picked = selection.picked
        let isMarked = !picked.isEmpty && picked.allSatisfy(\.isBookmarked)
        HStack(spacing: 0) {
            if selection.downloads { button(T.chapters.downloadIt, "arrow.down.circle", .download).disabled(picked.isEmpty) }
            button(T.chapters.markRead, "checkmark", .read).disabled(picked.allSatisfy(\.isRead))
            button(T.chapters.markUnread, "arrow.uturn.backward", .unread).disabled(!picked.contains { $0.isRead || $0.isRemembered })
            button(isMarked ? T.chapters.removeBookmark : T.chapters.bookmark, isMarked ? "bookmark.slash" : "bookmark", isMarked ? .removeBookmark : .bookmark).disabled(picked.isEmpty)
        }
        .selectionBar(palette)
    }

    private func button(_ text: String, _ symbol: String, _ action: ChapterSelection.Action) -> some View {
        Button { withAnimation(.snappy) { selection.perform(action) } } label: { SelectionLabel(text, symbol) }
    }
}
