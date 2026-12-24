import SwiftUI
import VendettaCore

extension EnvironmentValues {
    /// The series whose screen this is, with every title it goes by.
    @Entry var seriesInfo: SeriesInfo? = nil
    /// What stood for the series before its page was there.
    @Entry var previewCover: String? = nil
}

/// Finds a series in the reading sources, and links the one the reader picks.
// parity: series.link
struct LinkSourceScreen: View {
    let info: SeriesInfo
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
                if app.defaultPlace == .server, app.sourceServer == nil {
                    ThemedList { ConnectServer() }
                } else if let sources {
                    results(settings.pinnedFirst(sources.filter {
                        SourceLanguages.shows($0.language) && !settings.hiddenSources.contains($0.id)
                    }))
                } else if let failure {
                    ErrorView(error: failure) { await load() }.frame(maxHeight: .infinity)
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .themedBackground(palette)
            // Also when coming back, as extensions may have changed meanwhile.
            .task(id: app.sourceServer) { await load() }
            .navigationTitle(T.linking.linkSource)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } } }
        }
    }

    @ViewBuilder
    private func results(_ shown: [ReadingSource]) -> some View {
        let titles = titles ?? [info.title] + info.altTitles
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 24) {
                Text(T.linking.pickTheSameSeriesIts)
                    .font(.subheadline).foregroundStyle(.secondary).padding(.horizontal, Sizes.margin)
                ForEach(shown, id: \.self) { source in
                    SourceMatches(source: source, titles: titles) { manga in
                        linked(SourceLink(place: source.place, source: source.id, sourceName: source.name, manga: manga.id, title: manga.title, cover: manga.cover, detail: manga.detail))
                        dismiss()
                    }
                }
                if let failure {
                    Text(T.linking.noAnswer(reason: failure.detail)).font(.footnote).foregroundStyle(.secondary).padding(.horizontal, Sizes.margin)
                }
                if shown.isEmpty {
                    ContentUnavailableView {
                        Label(T.linking.noSources, systemImage: "puzzlepiece.extension")
                    } description: {
                        Text(T.linking.getSomeToReadHere)
                    } actions: {
                        NavigationLink(T.linking.getSources) { ExtensionsScreen(place: app.defaultPlace) }
                    }
                }
            }
            .padding(.vertical, 12)
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: info.title)
        .onSubmit(of: .search) { if !query.isEmpty { self.titles = [query] } }
        .onChange(of: query) { if query.isEmpty { self.titles = nil } }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                NavigationLink { SourcesScreen(place: app.defaultPlace) } label: { Label(T.linking.readingSources, systemImage: "puzzlepiece.extension.fill").labelStyle(TileLabel(color: .orange)) }
            }
        }
    }

    private func load() async {
        failure = nil
        var found: [ReadingSource] = []
        for place in [SourcePlace.device, .server] where place == .device ? app.defaultPlace == .device : app.sourceServer != nil {
            do { found += try await app.core.readingSources(place: place) } catch {
                if error.isCancellation { return }
                failure = error.core
            }
        }
        if found != sources, !found.isEmpty || failure == nil { sources = found }
    }
}

/// One source's best guesses, side by side.
private struct SourceMatches: View {
    let source: ReadingSource
    let titles: [String]
    let pick: (SourceManga) -> Void

    @Environment(AppModel.self) private var app
    @State private var found: [SourceManga]?
    @State private var searched: [String]?
    @State private var error: CoreError?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SourceLabel(source: source).padding(.horizontal, Sizes.margin)
            if let found, searched == titles {
                if found.isEmpty {
                    Text(T.linking.nothingFound).font(.subheadline).foregroundStyle(.secondary).padding(.horizontal, Sizes.margin)
                } else {
                    Sideways {
                        LazyHStack(alignment: .top, spacing: 12) {
                            ForEach(found.prefix(20), id: \.id) { manga in
                                Button { pick(manga) } label: { card(manga) }.buttonStyle(PressStyle())
                            }
                        }
                    }
                }
            } else if let error {
                HStack {
                    Text(error.detail).font(.footnote).foregroundStyle(.secondary).lineLimit(3)
                    Spacer()
                    Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) {
                        SiteCheck.shared.allow(error.check)
                        Task { await search() }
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
        }
        .frame(width: 100)
        .accessibilityElement(children: .combine)
    }

    private func search() async {
        guard searched != titles else { return }
        error = nil
        do {
            let result = try await app.core.suggestSourceManga(place: source.place, source: source.id, titles: titles)
            (found, searched) = (result, titles)
        } catch {
            if !error.isCancellation { self.error = error.core }
        }
    }
}
