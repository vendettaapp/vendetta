import SwiftUI
import VendettaCore

/// Links everything that is read with one source to another one.
// parity: sources.move
struct MigrateSeriesScreen: View {
    /// Fetched if the caller doesn't have them.
    @State var sources: [ReadingSource] = []
    let tracker: Tracker
    /// The source that is picked already.
    var start: String?
    /// The only series that move, or none for all.
    var candidateSeries: [String] = []

    @State private var linkedSources: [LinkedSource] = []
    @State private var from: LinkedSource?
    @State private var to: MigrationTarget?
    @State private var keepsOldSource = true
    @State private var plan: MigrationPlan?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    private enum MigrationTarget: Hashable {
        /// Whichever has the series.
        case all
        case one(ReadingSource)

        var source: ReadingSource? { if case .one(let source) = self { source } else { nil } }
        var name: String { source?.name ?? T.everything.allSources }
    }
    private struct MigrationPlan: Identifiable {
        let id = UUID()
        let from: LinkedSource
        let to: MigrationTarget
        let series: [MigratableSeries]
        /// The sheet would show an old state of the switch.
        let keepsOldSource: Bool
    }

    var body: some View {
        ThemedForm {
            SwiftUI.Section {
                Picker(T.moving.from, selection: $from) {
                    Text(T.moving.choose).tag(LinkedSource?.none)
                    ForEach(linkedSources, id: \.self) { Text("\($0.name) · \($0.seriesCount)").tag(Optional($0)) }
                }
                Picker(T.moving.to, selection: $to) {
                    Text(T.moving.choose).tag(MigrationTarget?.none)
                    Text(T.everything.allSources).tag(Optional(MigrationTarget.all))
                    ForEach(sources.filter { $0.id != from?.source || $0.backend != from?.backend }, id: \.self) { Text(name($0)).tag(Optional(MigrationTarget.one($0))) }
                }
            } footer: {
                let problem = !candidateSeries.isEmpty && linkedSources.isEmpty ? T.moving.noneHasASource : from.flatMap { $0.isInstalled ? nil : T.moving.notInstalled(source: $0.name) }
                let notes = [problem, to == .all ? T.moving.toAnyOfThem : nil]
                if notes.contains(where: { $0 != nil }) { Text(Texts.joinSentences(notes[0], notes[1])).muted() }
            }
            SwiftUI.Section {
                Toggle(T.moving.keepTheOldSourceToo, isOn: $keepsOldSource)
            } footer: {
                Text(T.moving.theNewOneIsUsed).muted()
            }
            Button(from.map { T.moving.lookFor($0.seriesCount) } ?? T.moving.lookForSeries) {
                guard let from, let to else { return }
                do { plan = MigrationPlan(from: from, to: to, series: try app.core.seriesOnSource(tracker: tracker.id, place: from.backend, source: from.source, among: candidateSeries), keepsOldSource: keepsOldSource) } catch { self.error = error.core }
            }
            .disabled(from == nil || to == nil)
        }
        .navigationTitle(T.moving.moveSeries)
        .navigationBarTitleDisplayMode(.inline)
        // The other list leaves it out, but it may have been picked there before.
        .onChange(of: from) { if let source = to?.source, source.id == from?.source, source.backend == from?.backend { to = nil } }
        .onAppear(perform: reload)
        .onChange(of: app.undoCount, reload)
        .task {
            guard sources.isEmpty else { return }
            do { sources = try await app.core.migrationTargets() } catch { self.error = error.core }
        }
        .sheet(item: $plan, onDismiss: reload) { review($0) }
        .alert(for: $error)
    }

    /// Some extensions bring one source for each language, all with the same name.
    private func name(_ source: ReadingSource) -> String {
        sources.count { $0.name == source.name } > 1 ? "\(source.name) (\(SourceLanguages.name(source.language)))" : source.name
    }
    private func reload() {
        let isFirst = linkedSources.isEmpty
        linkedSources = app.core.logErrors { try $0.sourcesInUse(tracker: tracker.id, among: candidateSeries) } ?? []
        if isFirst { from = candidateSeries.isEmpty ? linkedSources.first { $0.source == start } : linkedSources.first }
        // The number may have changed.
        from = linkedSources.first { $0.source == from?.source && $0.backend == from?.backend }
    }

    private func review(_ m: MigrationPlan) -> some View {
        MatchReview(
            title: m.to.source.map { T.moving.toSource(source: $0.name) } ?? T.moving.moveSeries, confirmLabel: T.moving.move, confirmationText: { T.moving.question($0) }, from: m.from.name, to: m.to.name,
            rows: m.series.map { MatchRow(id: $0.series, title: $0.title, cover: $0.cover, detail: $0.chapter.map { T.moving.readUpTo(number: $0) } ?? T.moving.notStarted) },
            findMatch: { series in
                let found = try await app.core.matchForMigration(tracker: tracker.id, series: series, from: m.from, to: m.to.source)
                return MatchResult(isCertain: found.isCertain, options: found.candidates.enumerated().map { index, link in
                    option(link, in: m.to, index == 0 ? found.latestChapter.map { T.moving.hasUpTo(number: $0) } : nil)
                })
            },
            search: { try await app.core.searchForMigration(query: $0, from: m.from, to: m.to.source).map { option($0, in: m.to, nil) } },
            explain: { explainMigration(moved: UInt32($0), left: UInt32($1), old: m.from.name, new: m.to.source?.name, keepsOld: m.keepsOldSource) }
        ) { picks in
            let moves = picks.map { series, link in SeriesMigration(series: series, link: link) }
            let step = try app.core.migrateSeries(tracker: tracker.id, place: m.from.backend, source: m.from.source, moves: moves, keepsOld: m.keepsOldSource)
            app.linksChanged()
            app.offerUndo(step)
        }
    }

    /// Among all sources, each says which one it is from.
    private func option(_ link: SourceLink, in target: MigrationTarget, _ detail: String?) -> MatchOption<SourceLink> {
        let detail = [target == .all ? link.sourceName : nil, detail].compactMap(\.self).joined(separator: " · ")
        return MatchOption(id: "\(link.source) \(link.manga)", title: link.title, cover: link.cover, detail: detail, value: link)
    }
}
