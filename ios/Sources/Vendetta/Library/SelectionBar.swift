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
    @State private var isMoving = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        let entries = selected.compactMap { library.entries[$0] }
        HStack(spacing: 0) {
            Menu {
                ForEach(options.statuses, id: \.self) { status in
                    Button(Texts.observed(status.label()), systemImage: status.symbol) { change(entries) { $0.withStatus(status: status, item: $1) } }
                }
            } label: { SelectionLabel(T.categories.status, "book") }
            if let scale = options.score {
                Menu {
                    Button(T.categories.noScore) { change(entries) { tracking, _ in scored(tracking, nil) } }
                    ForEach(scale.choices(current: nil), id: \.self) { value in Button(score(value)) { change(entries) { tracking, _ in scored(tracking, value) } } }
                } label: { SelectionLabel(T.categories.score, "star") }
            }
            Button { isSorting = true } label: { SelectionLabel(T.categories.categories, "folder") }
            Menu { more(entries) } label: { SelectionLabel(T.common.more, "ellipsis") }
            Button(role: .destructive) { isRemoving = true } label: { SelectionLabel(T.common.remove, "trash") }
                .confirmationDialog(T.categories.removeQuestion(entries.count), isPresented: $isRemoving, titleVisibility: .visible) {
                    RemoveButtons(tracker: tracker.id, series: entries.map(\.item.id)) {
                        library.set(entries.map { ($0.item, nil) })
                        done()
                    }
                } message: { Text(T.categories.thisAlsoDeletesYourProgress) }
        }
        .disabled(entries.isEmpty)
        .selectionBar(palette)
        .sheet(isPresented: $isMoving, onDismiss: done) {
            NavigationStack { MigrateSeriesScreen(tracker: tracker, candidateSeries: entries.map(\.item.id).filter(app.isLinked)).toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { isMoving = false } } } }
                .modifier(UndoBar(bottom: 8)).environment(\.palette, palette)
        }
        .sheet(item: $linking, onDismiss: done) { TrackerMatchReview(tracker: tracker, other: $0, entries: entries) }
        .sheet(isPresented: $isSorting, onDismiss: done) { CategoryPicker(library: library, series: entries.map(\.item.id)).environment(\.palette, palette) }
    }

    @ViewBuilder private func more(_ entries: [LibraryEntry]) -> some View {
        // parity: library.read-many
        let behind = entries.compactMap { entry in caughtUpTracking(entry: entry).map { (entry.item, $0) } }
        Button(T.library.markAllRead, systemImage: "checkmark") {
            library.set(behind)
            done()
        }
        .disabled(behind.isEmpty)
        if case let linked = entries.map(\.item.id).filter(app.isLinked), !linked.isEmpty {
            // parity: library.download-many
            Menu(T.chapters.downloadIt, systemImage: "arrow.down.circle") {
                ForEach([AutoDownload.next3, .next5, .next10, .all], id: \.self) { count in
                    Button(Texts.observed(count.label())) {
                        app.downloads.add(linked, count, tracker: tracker.id)
                        done()
                    }
                }
            }
            // parity: library.move-many
            Button(T.sources.moveSeries, systemImage: "arrow.left.arrow.right") { isMoving = true }
        }
        // parity: library.link
        if case let others = app.linkedTrackers(of: tracker), !others.isEmpty {
            Menu(T.trackers.link, systemImage: "link") {
                ForEach(others, id: \.id) { other in Button { linking = other } label: { Label { Text(other.name) } icon: { MenuIcon(path: other.iconPath) } } }
            }
        }
    }

    private func scored(_ tracking: Tracking, _ score: Double?) -> Tracking {
        var copy = tracking
        copy.score = score
        return copy
    }

    private func change(_ entries: [LibraryEntry], _ edit: (Tracking, SeriesItem) -> Tracking) {
        library.set(entries.map { ($0.item, edit($0.tracking, $0.item)) })
        done()
    }
}

/// The answers to whether series should leave the library.
struct RemoveButtons: View {
    let tracker: String
    let series: [String]
    let remove: () -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        Button(T.common.remove, role: .destructive, action: remove)
        if let count = app.core.logErrors({ try $0.countDownloads(tracker: tracker, series: series) }), count > 0 {
            Button(T.library.removeWithDownloads(count), role: .destructive) { app.removeDownloads(tracker: tracker, series: series, with: remove) }
        }
    }
}
