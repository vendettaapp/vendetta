import SwiftUI
import VendettaCore

/// Chapters that are picked to change together.
@Observable
final class ChapterSelection {
    private(set) var ids: Set<String> = []
    private(set) var state: ChapterPicksState { didSet { ids = Set(state.ids) } }
    private let picks: ChapterPicks

    init(rows: [ChapterListItem], ids: [String]) {
        picks = ChapterPicks(rows: rows, ids: ids)
        state = picks.state()
        self.ids = Set(state.ids)
    }

    func toggle(_ id: String) { state = picks.toggle(id: id) }
    func toggle(_ volume: VolumeHeading) { state = picks.toggleVolume(ids: volume.chapterIds) }
    func toggleAll() { state = picks.toggleAll() }
    func selectRange(to id: String) { state = picks.pickRange(to: id) }
}

/// What can be done with the chapters that are selected, at the bottom of the screen.
// parity: chapters.select
struct ChapterSelectionBar: View {
    let model: ChapterListModel
    let selection: ChapterSelection
    @Environment(\.palette) private var palette

    var body: some View {
        let (actions, isEmpty) = (selection.state.actions, selection.ids.isEmpty)
        let isMarked = actions.areBookmarked
        HStack(spacing: 0) {
            if !model.links.isEmpty { button(T.chapters.downloadIt, "arrow.down.circle", model.download).disabled(isEmpty) }
            button(T.chapters.markAsRead, "checkmark", model.markRead).disabled(!actions.canMarkRead)
            button(T.chapters.markAsUnread, "arrow.uturn.backward", model.markUnread).disabled(!actions.canMarkUnread)
            button(isMarked ? T.chapters.removeBookmark : T.chapters.bookmark, isMarked ? "bookmark.slash" : "bookmark") { model.bookmark($0, !isMarked) }.disabled(isEmpty)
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
