import SwiftUI
import VendettaCore

/// Gives genres their colors, or hides them.
struct GenreColorsScreen: View {
    let tracker: Tracker
    @State private var genres: [FilterOption]?
    @State private var error: CoreError?
    @State private var query = ""
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app

    private func isHidden(_ genre: String) -> Bool { settings.hiddenGenres[tracker.id]?.contains(genre) == true }

    private var chosen: [String: String] { settings.genreColors[tracker.id] ?? [:] }

    var body: some View {
        @Bindable var settings = settings
        ThemedList {
            SwiftUI.Section {
                Toggle(T.genres.colorsOnCovers, isOn: $settings.options.showsGenreColors)
            } footer: {
                Text(T.genres.aGenreWithAColor)
            }
            if let genres {
                let found = genres.filter { query.isEmpty || $0.title.localizedStandardContains(query) }
                let hidden = found.filter { isHidden($0.title) }
                let colored = found.filter { chosen[$0.title] != nil && !isHidden($0.title) }
                if !hidden.isEmpty { SwiftUI.Section(T.genres.hidden) { ForEach(hidden, id: \.id, content: row) } }
                if !colored.isEmpty { SwiftUI.Section(T.genres.withAColor) { ForEach(colored, id: \.id, content: row) } }
                let others = found.filter { chosen[$0.title] == nil && !isHidden($0.title) }
                if !others.isEmpty { SwiftUI.Section(colored.isEmpty && hidden.isEmpty ? T.genres.genres : T.genres.others) { ForEach(others, id: \.id, content: row) } }
                if found.isEmpty, !query.isEmpty { ContentUnavailableView.search(text: query) }
                if !chosen.isEmpty {
                    SwiftUI.Section { Button(T.genres.removeAllColors, role: .destructive) { settings.genreColors[tracker.id] = nil } }
                }
            } else if let error {
                ErrorView(error: error, compact: true) { await load() }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .searchable($query, prompt: T.genres.searchGenres, isShown: genres?.isEmpty != true)
        .navigationTitle(T.settings.genreMarkers)
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
    }

    private func row(_ genre: FilterOption) -> some View {
        Menu {
            HideGenreButton(tracker: tracker.id, genre: genre.title)
            GenreColorPicker(tracker: tracker.id, genre: genre.title).pickerStyle(.inline)
        } label: {
            HStack {
                Text(genre.title).foregroundStyle(Color.primary)
                Spacer()
                if isHidden(genre.title) {
                    Image(systemName: "eye.slash").foregroundStyle(.secondary)
                } else if let color = chosen[genre.title].flatMap(Color.init(hex:)) {
                    GenreSquare(color: color, size: 20)
                } else {
                    RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(.tertiary, lineWidth: 1).frame(width: 20, height: 20)
                }
            }
            .contentShape(.rect)
        }
        .accessibilityValue(isHidden(genre.title) ? T.genres.isHidden : genrePalette().first { $0.hex == chosen[genre.title] }?.name ?? T.genres.noColor)
    }

    private func load() async {
        error = nil
        do {
            let filters = try await app.core.fetchSearchFilters(tracker: tracker.id, chosen: [:])
            genres = filters.lazy.compactMap { filter -> [FilterOption]? in
                if case .multiSelect("genres", _, let options, _) = filter { options } else { nil }
            }.first?.sorted { $0.title.localizedCompare($1.title) == .orderedAscending } ?? []
        } catch {
            if !error.isCancellation, genres == nil { self.error = error.core }
        }
    }
}
