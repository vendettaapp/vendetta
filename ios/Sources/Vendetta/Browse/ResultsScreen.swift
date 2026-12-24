import SwiftUI
import VendettaCore

/// Results opened from elsewhere, such as a genre.
struct ResultsScreen: View {
    let tracker: Tracker
    let query: String
    @State var filters: [String: FilterValue]
    @State private var text = ""

    var body: some View {
        // One source has no search of its own elsewhere.
        if tracker.leadingFilter != nil, query.isEmpty {
            results(text).searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: T.search.search).autocorrectionDisabled()
        } else {
            results(query)
        }
    }
    private func results(_ query: String) -> some View {
        ResultsView(tracker: tracker, query: query, filters: $filters)
            .navigationTitle(self.query.isEmpty ? T.search.browse : self.query)
            .navigationBarTitleDisplayMode(.inline)
    }
}

// parity: search.rows
struct ResultsView: View {
    let tracker: Tracker
    let query: String
    @Binding var filters: [String: FilterValue]
    /// Shows a saved search. Only where the query can change.
    var open: ((SavedSearch) -> Void)?
    /// A result was opened.
    var found: () -> Void = {}
    @Environment(AppSettings.self) private var settings
    @Environment(\.perform) private var perform
    @State private var model = SearchModel()
    @State private var editsFilters = false
    @AppStorage("covers search") private var showsCovers = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    /// What decides which filters there are.
    private var leading: FilterValue? { tracker.leadingFilter.flatMap { filters[$0] } }
    /// What the reader changes by hand. The other filters belong to what was chosen before. The sheet sees to that itself.
    private var chosen: Binding<[String: FilterValue]> {
        Binding(get: { filters }, set: { new in
            guard let id = tracker.leadingFilter, new[id] != filters[id] else { return filters = new }
            filters = new.filter { $0.key == id }
        })
    }
    private struct Leading: Equatable {
        let value: FilterValue?
        let generation: Int
        let isEditing: Bool
    }
    private struct Request: Equatable {
        let query: String
        let filters: [String: FilterValue]
        let generation: Int
        let hidesLibrary: Bool
    }

    var body: some View {
        @Bindable var settings = settings
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 4) {
                FilterBar(available: model.available, filters: chosen, tracker: tracker, query: query, open: open) { editsFilters = true }
                if let error = model.error {
                    ErrorView(error: error) { await search() }.padding(.top, 60)
                } else if model.items.isEmpty, model.hasLoaded, !model.isLoading {
                    ContentUnavailableView {
                        Label(T.search.noResults, systemImage: "magnifyingglass")
                    } description: {
                        Text(filters.isEmpty ? T.search.checkTheSpellingOrTry : T.search.tryRemovingSomeFilters)
                    }
                    .padding(.top, 60)
                } else if model.items.isEmpty {
                    PlaceholderView(shape: .shape(.rows)).padding(.top, 8)
                } else {
                    SeriesList(items: app.wanted(model.items), layout: .rows, section: "results")
                        .opacity(model.isLoading && model.cursor == nil ? 0.6 : 1)
                    if let cursor = model.cursor {
                        MoreView(batch: cursor, error: model.moreError) { await model.more(tracker, app.core, query: query, filters: filters) }
                    }
                }
                if !model.notes.isEmpty, !model.isLoading {
                    Text(model.notes.joined(separator: "\n")).font(.footnote).foregroundStyle(palette.muted).padding(Sizes.margin)
                }
            }
        }
        .environment(\.showsCovers, showsCovers)
        .environment(\.perform, Performer(open: { screen in
            if case .series = screen { found() }
            perform.open(screen)
        }, openURL: perform.openURL, openSheet: perform.openSheet))
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                LayoutMenu(showsCovers: $showsCovers) {
                    // parity: search.hide-library
                    if app.library != nil { Toggle(T.search.hideSeriesInYourLibrary, systemImage: "eye.slash", isOn: $settings.options.hidesLibrary) }
                }
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .themedBackground(palette)
        // Some sources have more to choose from once they were searched.
        // And closing the sheet can leave those of a source that wasn't applied.
        .task(id: Leading(value: leading, generation: app.generation, isEditing: editsFilters && tracker.leadingFilter != nil)) { await model.loadFilters(tracker, app.core, chosen: filters) }
        .task(id: Request(query: query, filters: filters, generation: app.generation, hidesLibrary: settings.hidesLibrary)) {
            // Wait for a pause in typing.
            if model.hasLoaded { try? await Task.sleep(for: .milliseconds(300)) }
            if !Task.isCancelled { await search() }
        }
        .sheet(isPresented: $editsFilters) {
            FilterSheet(available: model.available, filters: $filters, leading: tracker.leadingFilter, load: { await model.loadFilters(tracker, app.core, chosen: $0) }).environment(\.palette, palette).tint(palette.link)
        }
    }

    private func search() async {
        await model.search(tracker, app.core, query: query, filters: filters)
        // They may have failed to load while there was no connection.
        if model.error == nil, model.available.isEmpty { await model.loadFilters(tracker, app.core, chosen: filters) }
    }
}
