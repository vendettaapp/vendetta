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
        let (summary, tracker, file, core) = (self.file.summary(), self.tracker, self.file, app.core)
        let name = summary.app
        MatchReview(
            title: T.import.fromApp(app: name), confirmLabel: T.import.import, confirmationText: { T.import.question($0) }, from: name, to: tracker.name,
            rows: file.series().map { MatchRow(id: String($0.index), title: $0.title, cover: $0.cover, detail: $0.detail) },
            findMatch: { id in
                let found = try await app.core.matchImport(tracker: tracker.id, file: file, index: UInt32(id)!)
                return MatchResult(isCertain: found.isCertain, options: found.candidates.map(option))
            },
            search: { try await app.core.searchImportCandidates(tracker: tracker.id, query: $0).map(option) },
            warning: Texts.joinSentences(summary.note, tracker.canLogin ? T.import.toAccount(tracker: tracker.name) : T.`import`.progressNeverGoesBack),
            savePick: { id, found, pick in
                let match = ImportMatch(isCertain: found.isCertain, candidates: found.options.map(\.value))
                Task { _ = try? await core.runInBackground { core in core.logErrors { try $0.saveImportPick(tracker: tracker.id, file: file, index: UInt32(id)!, found: match, pick: pick) } } }
            },
            compare: { picks in
                let picks = importPicks(picks)
                let compared = try await core.runInBackground { try $0.compareImport(tracker: tracker.id, file: file, picks: picks) }
                func group(_ title: String, _ effect: ImportEffect) -> MatchGroup {
                    MatchGroup(title: title, details: Dictionary(uniqueKeysWithValues: compared.filter { $0.effect == effect }.map { (String($0.index), $0.detail) }))
                }
                return [group(T.import.newSeries, .added), group(T.import.differs, .different), group(T.import.alreadyThere, .same)]
            }
        ) { picks in
            let report = try await app.finishImport(file, importPicks(picks), into: tracker.id)
            let missing = report.missingSources.isEmpty ? "" : "\n\n" + T.import.getSources(names: Texts.list(report.missingSources))
            let series = T.counts.series(report.seriesCount)
            let text = report.chapterCount == 0 ? T.import.doneSeries(series: series) : T.import.done(chapters: T.counts.readChapters(report.chapterCount), series: series)
            done(text + missing, report.availableExtensions)
        }
    }

    private func importPicks(_ picks: [String: SeriesItem]) -> [ImportPick] { picks.map { ImportPick(index: UInt32($0.key)!, item: $0.value) } }
    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
}
