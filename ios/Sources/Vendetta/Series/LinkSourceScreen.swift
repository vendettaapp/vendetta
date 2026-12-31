import SwiftUI
import VendettaCore

extension EnvironmentValues {
    /// The series whose screen this is, with every title it goes by.
    @Entry var seriesInfo: SeriesInfo? = nil
    /// What stood for the series before its page was there.
    @Entry var previewCover: String? = nil
}

/// Finds a series in the reading sources, and links the one the user picks.
// parity: series.link
struct LinkSourceScreen: View {
    let tracker: Tracker
    let item: SeriesItem
    let linked: (SourceLink) -> Void

    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss
    @State private var sources: [ReadingSource]?
    @State private var failure: CoreError?
    @State private var query = ""
    /// What the sources are asked for: the series' own titles until something else is submitted.
    @State private var titles: [String]?

    var body: some View {
        NavigationStack {
            ZStack {
                if let sources {
                    let shown = sources.filter { SourceLanguages.shows($0.language) && !settings.hiddenSources.contains($0.id) }
                    if shown.isEmpty { noSources(areHidden: !sources.isEmpty) } else { results(settings.pinnedFirst(shown)) }
                } else if let failure {
                    ErrorView(error: failure) { await load() }.frame(maxHeight: .infinity)
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .themedBackground(palette)
            // Also when coming back, as extensions may have changed meanwhile.
            .task(id: app.servers) { await load() }
            .navigationTitle(T.linking.linkSource)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .primaryAction) {
                    NavigationLink { SourcesScreen() } label: { Label(T.linking.readingSources, systemImage: "puzzlepiece.extension.fill").labelStyle(TileLabel(color: .orange)) }
                }
            }
        }
    }

    /// Those that are there can be turned off, or be in other languages.
    private func noSources(areHidden: Bool) -> some View {
        ContentUnavailableView {
            Label(areHidden ? T.everything.allSourcesAreHidden : T.linking.noSources, systemImage: "puzzlepiece.extension")
        } description: {
            Text(areHidden ? T.everything.sourcesAreNotSelected : T.linking.getSomeToReadHere)
        } actions: {
            NavigationLink(areHidden ? T.linking.readingSources : T.linking.getSources) { if app.canRunExtensions, !areHidden { ExtensionsScreen(place: .device) } else { SourcesScreen() } }
        }
    }

    @ViewBuilder
    private func results(_ shown: [ReadingSource]) -> some View {
        let titles = titles ?? [item.title] + item.otherTitles
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 24) {
                Text(T.linking.pickTheSameSeriesIts)
                    .font(.subheadline).muted().padding(.horizontal, Sizes.margin)
                ForEach(shown, id: \.self) { source in
                    SourceSearchResults(source: source, titles: titles, tracker: tracker.id, series: item.id) { manga in
                        linked(source.link(to: manga))
                        dismiss()
                    }
                }
                if let failure {
                    Text(T.linking.noAnswer(reason: failure.short)).font(.footnote).muted().padding(.horizontal, Sizes.margin)
                }
            }
            .padding(.vertical, 12)
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: item.title)
        .onSubmit(of: .search) { if !query.isEmpty { self.titles = [query] } }
        .onChange(of: query) { if query.isEmpty { self.titles = nil } }
    }

    private func load() async {
        failure = nil
        var found: [ReadingSource] = []
        for place in app.core.logErrors({ try $0.sourceBackends() }) ?? [] {
            do { found += try await app.core.readingSources(place: place) } catch {
                if error.isCancellation { return }
                failure = error.core
            }
        }
        if found != sources, !found.isEmpty || failure == nil { sources = found }
    }
}

private extension ReadingSource {
    func link(to manga: SourceManga) -> SourceLink {
        SourceLink(backend: backend, source: id, sourceName: name, manga: manga.id, title: manga.title, cover: manga.cover, detail: manga.detail)
    }
}

/// One source's best guesses, side by side.
private struct SourceSearchResults: View {
    let source: ReadingSource
    let titles: [String]
    let tracker: String
    let series: String
    /// What the source has of its best guess.
    @State private var summary: SourceSummary?
    let pick: (SourceManga) -> Void

    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @State private var results: [SourceManga]?
    @State private var searchedTitles: [String]?
    @State private var error: CoreError?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SourceLabel(source: source).padding(.horizontal, Sizes.margin)
            if let results, searchedTitles == titles {
                if results.isEmpty {
                    Text(T.linking.nothingFound).font(.subheadline).muted().padding(.horizontal, Sizes.margin)
                } else {
                    Sideways {
                        LazyHStack(alignment: .top, spacing: 12) {
                            ForEach(results.prefix(20), id: \.id) { manga in
                                Button { pick(manga) } label: { card(manga) }.buttonStyle(PressStyle())
                            }
                        }
                    }
                }
            } else if let error {
                LabelValueLayout(spacing: Sizes.gap) {
                    Text(error.short).font(.footnote).muted().lines(3).frame(maxWidth: .infinity, alignment: .leading)
                    Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) {
                        Task {
                            await SiteCheck.shared.open(error.check)
                            await search()
                        }
                    }.font(.footnote.weight(.semibold))
                }
                .padding(.horizontal, Sizes.margin)
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 170)
            }
        }
        .task(id: titles) { await search() }
    }

    private func card(_ manga: SourceManga) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Cover(url: manga.cover, width: 100)
            Text(manga.title).font(.caption).foregroundStyle(.primary).lineLimit(2, reservesSpace: true).multilineTextAlignment(.leading)
            // parity: series.source-facts
            if manga.id == results?.first?.id, let summary {
                Text(summary.text).font(.caption2).foregroundStyle(summary.isMissingChapters ? AnyShapeStyle(.red) : AnyShapeStyle(palette.muted)).lineLimit(3).multilineTextAlignment(.leading)
            }
        }
        .frame(width: 100)
        .accessibilityElement(children: .combine)
    }

    private func search() async {
        guard searchedTitles != titles else { return }
        error = nil
        do {
            let result = try await app.core.suggestSourceManga(place: source.backend, source: source.id, titles: titles)
            (results, searchedTitles, summary) = (result, titles, nil)
            guard let best = result.first else { return }
            let known = try? await app.core.fetchSourceSummary(tracker: tracker, series: series, link: source.link(to: best))
            withAnimation { summary = known }
        } catch {
            if !error.isCancellation { self.error = error.core }
        }
    }
}
