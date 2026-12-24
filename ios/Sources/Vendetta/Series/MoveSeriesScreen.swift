import SwiftUI
import VendettaCore

/// Links everything that is read with one source to another one.
// parity: sources.move
struct MoveSeriesScreen: View {
    let sources: [ReadingSource]
    let tracker: Tracker

    @State private var used: [SourceUse] = []
    @State private var from: SourceUse?
    @State private var to: ReadingSource?
    @State private var keepsOld = true
    @State private var moving: Moving?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    private struct Moving: Identifiable {
        let id = UUID()
        let from: SourceUse
        let to: ReadingSource
        let series: [MovableSeries]
    }

    var body: some View {
        ThemedForm {
            SwiftUI.Section {
                Picker(T.moving.from, selection: $from) {
                    Text(T.moving.choose).tag(SourceUse?.none)
                    ForEach(used, id: \.self) { Text("\($0.name) · \($0.series)").tag(Optional($0)) }
                }
                Picker(T.moving.to, selection: $to) {
                    Text(T.moving.choose).tag(ReadingSource?.none)
                    ForEach(sources.filter { $0.id != from?.source || $0.place != from?.place }, id: \.self) { Text(name($0)).tag(Optional($0)) }
                }
            } footer: {
                if let from, !from.installed { Text(T.moving.notInstalled(source: from.name)) }
            }
            SwiftUI.Section {
                Toggle(T.moving.keepTheOldSourceToo, isOn: $keepsOld)
            } footer: {
                Text(T.moving.theNewOneIsUsed)
            }
            Button(from.map { T.moving.lookFor($0.series) } ?? T.moving.lookForSeries) {
                guard let from, let to else { return }
                do { moving = Moving(from: from, to: to, series: try app.core.seriesOnSource(tracker: tracker.id, place: from.place, source: from.source)) } catch { self.error = error.core }
            }
            .disabled(from == nil || to == nil)
        }
        .navigationTitle(T.moving.moveSeries)
        .navigationBarTitleDisplayMode(.inline)
        // The other list leaves it out, but it may have been picked there before.
        .onChange(of: from) { if let to, to.id == from?.source, to.place == from?.place { self.to = nil } }
        .onAppear(perform: reload)
        .sheet(item: $moving, onDismiss: reload) { review($0) }
        .alert(for: $error)
    }

    /// Some extensions bring one source for each language, all with the same name.
    private func name(_ source: ReadingSource) -> String {
        sources.count { $0.name == source.name } > 1 ? "\(source.name) (\(SourceLanguages.name(source.language)))" : source.name
    }
    private func reload() {
        used = (try? app.core.sourcesInUse(tracker: tracker.id)) ?? []
        // The number may have changed.
        from = used.first { $0.source == from?.source && $0.place == from?.place }
    }

    private func review(_ m: Moving) -> some View {
        MatchReview(
            title: T.moving.toSource(source: m.to.name), verb: T.moving.move, question: { T.moving.question($0) }, from: m.from.name, to: m.to.name,
            rows: m.series.map { MatchRow(id: $0.series, title: $0.title, cover: $0.cover, detail: $0.chapter.map { T.moving.readUpTo(number: $0) } ?? T.moving.notStarted) },
            look: { series in
                let found = try await app.core.matchOnSource(tracker: tracker.id, series: series, place: m.to.place, source: m.to.id)
                return MatchAnswer(isCertain: found.isCertain, options: found.candidates.enumerated().map { index, manga in
                    option(manga, index == 0 ? found.latest.map { T.moving.hasUpTo(number: $0) } : nil)
                })
            },
            search: { try await app.core.searchSource(place: m.to.place, source: m.to.id, query: $0, page: 1).items.map { option($0, nil) } },
            note: keepsOld ? T.moving.staysLinked(new: m.to.name, old: m.from.name) : T.moving.isUnlinked(old: m.from.name)
        ) { picks in
            let moves = picks.map { series, manga in
                SourceMove(series: series, link: SourceLink(place: m.to.place, source: m.to.id, sourceName: m.to.name, manga: manga.id, title: manga.title, cover: manga.cover, detail: manga.detail))
            }
            try app.core.moveSeries(tracker: tracker.id, place: m.from.place, source: m.from.source, moves: moves, keepsOld: keepsOld)
            app.linksChanged()
        }
    }

    private func option(_ manga: SourceManga, _ detail: String?) -> MatchOption<SourceManga> {
        MatchOption(id: manga.id, title: manga.title, cover: manga.cover, detail: detail ?? "", value: manga)
    }
}
