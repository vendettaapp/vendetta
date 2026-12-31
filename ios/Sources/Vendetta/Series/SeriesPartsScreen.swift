import SwiftUI
import VendettaCore

/// Which tabs and parts the series of a tracker show, and in what order.
// parity: series.parts
struct SeriesPartsScreen: View {
    let tracker: Tracker
    let series: String
    @State private var error: CoreError?
    @State private var known = Memoized<Int, [SeriesPartGroup]>()
    /// How often a row came in.
    @State private var additions = 0
    @State private var asks = false
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let groups = known.value(for: app.pageRevision) { app.core.logErrors { try $0.seriesPageParts(tracker: tracker.id, series: series) } ?? [] }
        ThemedList {
            ForEach(groups, id: \.id) { group in
                let (shown, hidden) = (group.parts.filter(\.isVisible), group.parts.filter { !$0.isVisible })
                SwiftUI.Section {
                    // Rows that come in later don't get their handles without a new name.
                    ForEach(shown, id: \.id) { part in Text(part.title).lineLimit(1).id("\(part.id) \(additions)").deleteDisabled(!part.canHide) }
                        .onMove { from, to in
                            var ids = shown.map(\.id)
                            ids.move(fromOffsets: from, toOffset: to)
                            set(group, ids)
                        }
                        .onDelete { gone in
                            let removed = gone.map { shown[$0].id }
                            set(group, shown.map(\.id).filter { !removed.contains($0) })
                        }
                    ForEach(hidden, id: \.id) { part in AddPartRow(title: part.title) { set(group, shown.map(\.id) + [part.id]) } }
                } header: { Text(group.title).muted() } footer: {
                    if group.id == groups.first?.id { Text(T.pageEditor.seriesPageText(tracker: tracker.site)).muted() }
                }
            }
            SwiftUI.Section {
                Button(T.pageEditor.resetPage, role: .destructive) { asks = true }
                    .confirmationDialog(T.pageEditor.resetThisPage, isPresented: $asks, titleVisibility: .visible) {
                        Button(T.pageEditor.resetPage, role: .destructive) { attempt { try app.core.resetSeriesPage(tracker: tracker.id) } }
                    }
            }
        }
        .environment(\.editMode, .constant(.active))
        .navigationTitle(T.pageEditor.seriesPage)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        .alert(for: $error)
    }

    private func set(_ group: SeriesPartGroup, _ ids: [String]) {
        if ids.count > group.parts.filter(\.isVisible).count { additions += 1 }
        attempt { try app.core.setSeriesPageParts(tracker: tracker.id, series: series, group: group.id, shown: ids) }
    }
    private func attempt(_ change: () throws -> Void) {
        do { try change() } catch { self.error = error.core }
        withAnimation { app.pageChanged() }
    }
}
