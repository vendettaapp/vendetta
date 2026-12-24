import SwiftUI
import VendettaCore

/// What can be done with the series that are selected, at the bottom of the screen.
// parity: library.select
struct SelectionBar: View {
    let tracker: Tracker
    let library: LibraryModel
    let options: TrackingOptions
    let selected: Set<String>
    let done: () -> Void
    @State private var isSorting = false
    @State private var isRemoving = false
    @State private var linking: Tracker?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        let entries = selected.compactMap { library.entries[$0] }
        HStack(spacing: 0) {
            Menu {
                ForEach(options.statuses, id: \.self) { status in
                    Button(Texts.said(status.label()), systemImage: status.symbol) { change(entries) { $0.status = status } }
                }
            } label: { SelectionLabel(T.categories.status, "book") }
            if let scale = options.score {
                Menu {
                    Button(T.categories.noScore) { change(entries) { $0.score = nil } }
                    ForEach(scale.options(including: nil), id: \.self) { value in Button(score(value)) { change(entries) { $0.score = value } } }
                } label: { SelectionLabel(T.categories.score, "star") }
            }
            Button { isSorting = true } label: { SelectionLabel(T.categories.categories, "folder") }
            // parity: library.link
            if case let others = app.others(than: tracker), !others.isEmpty {
                Menu {
                    ForEach(others, id: \.id) { other in Button { linking = other } label: { Label { Text(other.name) } icon: { MenuIcon(path: other.iconPath) } } }
                } label: { SelectionLabel(T.trackers.link, "link") }
            }
            Button(role: .destructive) { isRemoving = true } label: { SelectionLabel(T.common.remove, "trash") }
                .confirmationDialog(T.categories.removeQuestion(entries.count), isPresented: $isRemoving, titleVisibility: .visible) {
                    Button(T.common.remove, role: .destructive) {
                        library.set(entries.map { ($0.item, nil) })
                        done()
                    }
                } message: { Text(T.categories.thisAlsoDeletesYourProgress) }
        }
        .disabled(entries.isEmpty)
        .selectionBar(palette)
        .sheet(item: $linking, onDismiss: done) { LinkReview(tracker: tracker, other: $0, entries: entries) }
        .sheet(isPresented: $isSorting, onDismiss: done) { CategoryPicker(library: library, series: entries.map(\.item.id)).environment(\.palette, palette) }
    }

    private func change(_ entries: [LibraryEntry], _ edit: (inout Tracking) -> Void) {
        library.set(entries.map { entry in
            var tracking = entry.tracking
            edit(&tracking)
            return (entry.item, tracking)
        })
        done()
    }
}
