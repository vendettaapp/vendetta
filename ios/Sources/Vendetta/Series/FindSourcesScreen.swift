import SwiftUI
import VendettaCore

/// Looks for a source for everything that is being read without one. The queue does it, so it goes on when this is closed.
// parity: sources.find-library
struct FindSourcesScreen: View {
    let tracker: Tracker
    @State private var search: SourceSearchStatus?
    @State private var linking: SeriesToLink?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    private struct SeriesToLink: Identifiable {
        let item: SeriesItem
        var id: String { item.id }
    }

    var body: some View {
        ThemedList {
            if let search {
                if search.pendingCount > 0 {
                    SwiftUI.Section {
                        HStack(spacing: Sizes.gap) {
                            if app.downloads.pauseReason == nil { ProgressView() }
                            Text(T.finding.left(Int(search.pendingCount))).monospacedDigit()
                        }
                        Button(T.common.cancel, role: .destructive) { change { try $0.endSourceSearch(tracker: tracker.id) } }
                    } footer: { if let pause = app.downloads.pauseReason { Text(pause).muted() } }
                } else if search.unsearchedCount > 0 {
                    SwiftUI.Section {
                        Text(T.finding.withoutSource(Int(search.unsearchedCount)))
                        Button(T.finding.findSources) { change { _ = try $0.startSourceSearch(tracker: tracker.id) } }
                    } footer: { Text(T.finding.whatHappens).muted() }
                } else if search.ambiguous.isEmpty, search.found.isEmpty {
                    ContentUnavailableView(T.finding.everythingHasOne, systemImage: "checkmark.circle")
                } else if !search.ambiguous.isEmpty {
                    Button(T.finding.searchAgain) { change { _ = try $0.startSourceSearch(tracker: tracker.id) } }
                }
                if !search.ambiguous.isEmpty {
                    SwiftUI.Section { ForEach(search.ambiguous, id: \.item.id) { row in line(row) { linking = SeriesToLink(item: row.item) } } } header: {
                        Text("\(T.matching.checkThese) · \(search.ambiguous.count)").muted()
                    } footer: { Text(T.finding.chooseTheSource).muted() }
                }
                if !search.found.isEmpty {
                    SwiftUI.Section("\(T.matching.found) · \(search.found.count)") { ForEach(search.found, id: \.item.id) { row in line(row) { app.show(row.item.id, of: tracker.id) } } }
                }
            }
        }
        .navigationTitle(T.finding.findSources)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: [app.downloads.revision, app.linkRevision]) {
            if let found = try? await app.core.runInBackground({ [tracker] in $0.logErrors { try $0.sourceSearchStatus(tracker: tracker.id) } }) { search = found }
        }
        .sheet(item: $linking) { found in
            LinkSourceScreen(tracker: tracker, item: found.item) { link in
                app.core.showErrors { try $0.linkSource(tracker: tracker.id, series: found.item.id, link: link) }
                app.linksChanged()
            }
            .environment(\.palette, palette)
        }
    }

    private func line(_ row: SearchedSeries, open: @escaping () -> Void) -> some View {
        Button(action: open) {
            HStack(spacing: Sizes.gap) {
                Cover(url: row.item.cover, width: Sizes.cover, isMature: row.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(row.item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    Text(row.text).font(.footnote).muted()
                }
                .multilineTextAlignment(.leading)
            }
        }
        .foregroundStyle(Color.primary)
    }
    private func change(_ change: (Vendetta) throws -> Void) {
        app.core.showErrors(change)
        app.downloads.run("the user changed the search for sources")
    }
}
