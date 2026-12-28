import SwiftUI
import VendettaCore

/// Finds the series of another app's backup on the tracker, and adds those that the user agrees with.
// parity: backup.import
struct ImportScreen: View {
    let file: ImportFile
    let tracker: Tracker
    /// Gets what to say about it, and the extensions that are on offer for what is missing.
    let done: (String, [String]) -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        let name = file.summary().app
        MatchReview(
            title: T.import.fromApp(app: name), confirmLabel: T.import.import, confirmationText: { T.import.question($0) }, from: name, to: tracker.name,
            rows: file.series().map { MatchRow(id: String($0.index), title: $0.title, cover: $0.cover, detail: $0.detail) },
            findMatch: { id in
                let found = try await app.core.matchImport(tracker: tracker.id, file: file, index: UInt32(id)!)
                return MatchResult(isCertain: found.isCertain, options: found.candidates.map(option))
            },
            search: { try await app.core.searchImportCandidates(tracker: tracker.id, query: $0).map(option) },
            warning: tracker.canLogin ? T.import.toAccount(tracker: tracker.name) : T.`import`.progressNeverGoesBack
        ) { picks in
            let report = try await app.finishImport(file, picks.map { ImportPick(index: UInt32($0.key)!, item: $0.value) }, into: tracker.id)
            let missing = report.missingSources.isEmpty ? "" : "\n\n" + T.import.getSources(names: Texts.list(report.missingSources))
            done(T.import.done(chapters: T.counts.readChapters(report.chapterCount), series: T.counts.series(report.seriesCount)) + missing, report.availableExtensions)
        }
    }

    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
}
