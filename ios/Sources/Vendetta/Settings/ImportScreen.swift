import SwiftUI
import VendettaCore

/// Finds the series of another app's backup on the tracker, and adds those that the reader agrees with.
// parity: backup.import
struct ImportScreen: View {
    let file: ImportFile
    let tracker: Tracker
    /// Gets what to say about it.
    let done: (String) -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        let name = file.summary().app
        MatchReview(
            title: T.import.fromApp(app: name), verb: T.import.import, question: { T.import.question($0) }, from: name, to: tracker.name,
            rows: file.series().map { MatchRow(id: String($0.index), title: $0.title, cover: $0.cover, detail: $0.detail) },
            look: { id in
                let found = try await app.core.matchImport(tracker: tracker.id, file: file, index: UInt32(id)!)
                return MatchAnswer(isCertain: found.isCertain, options: found.candidates.map(option))
            },
            search: { try await app.core.searchForImport(tracker: tracker.id, query: $0).map(option) },
            note: tracker.canLogin ? T.import.toAccount(tracker: tracker.name) : T.`import`.progressNeverGoesBack
        ) { picks in
            let report = try await app.finishImport(file, picks.map { ImportPick(index: UInt32($0.key)!, item: $0.value) }, into: tracker.id)
            let missing = report.missingSources.isEmpty ? "" : "\n\n" + T.import.getSources(names: Texts.list(report.missingSources))
            done(T.import.done(chapters: T.counts.readChapters(report.chapters), series: T.counts.series(report.series)) + missing)
        }
    }

    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
}
