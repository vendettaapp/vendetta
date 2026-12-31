import SwiftUI
import VendettaCore

/// Results opened from elsewhere, such as a genre.
struct ResultsScreen: View {
    let tracker: Tracker
    let query: String
    @State var filters: [String: FilterValue]
    @State private var text = ""
    @State private var model = SearchModel()

    var body: some View {
        // One source has no search of its own elsewhere.
        if tracker.leadingFilter != nil, query.isEmpty {
            results(text).searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: model.hint(tracker, filters: filters) ?? T.search.search).autocorrectionDisabled()
        } else {
            results(query)
        }
    }
    private func results(_ query: String) -> some View {
        ResultsView(tracker: tracker, model: model, query: query, filters: $filters)
            .navigationTitle(self.query.isEmpty ? T.search.browse : self.query)
            .navigationBarTitleDisplayMode(.inline)
    }
}

// parity: search.rows
struct ResultsView: View {
    let tracker: Tracker
    let model: SearchModel
    let query: String
    @Binding var filters: [String: FilterValue]
    /// Shows a saved search. Only where the query can change.
    var open: ((SavedSearch) -> Void)?
    /// A result was opened.
    var found: () -> Void = {}
    @Environment(AppSettings.self) private var settings
    @Environment(\.perform) private var perform
    @State private var editsFilters = false
    @State private var openCopies: SeriesCopies?
    @AppStorage("covers search") private var showsCovers = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    /// What decides which filters there are.
    private var leadingFilterValue: FilterValue? { tracker.leadingFilter.flatMap { filters[$0] } }
    /// Without any there is nothing to filter. An address can still be pasted.
    private var hasSources: Bool { if case .NoSources = model.error { false } else { true } }
    /// What the user changes by hand. The other filters belong to what was chosen before. The sheet sees to that itself.
    private var chosen: Binding<[String: FilterValue]> {
        Binding(get: { filters }, set: { new in
            guard let id = tracker.leadingFilter, new[id] != filters[id] else { return filters = new }
            filters = new.filter { $0.key == id }
        })
    }
    private struct FilterLoadKey: Equatable {
        let value: FilterValue?
        let generation: Int
        let isEditing: Bool
    }
    private struct SearchRequest: Equatable {
        let query: String
        let filters: [String: FilterValue]
        let generation: Int
        let hidesLibrary: Bool
    }

    var body: some View {
        @Bindable var settings = settings
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 4) {
                if hasSources { FilterBar(available: model.available, filters: chosen, tracker: tracker, query: query, open: open) { editsFilters = true } }
                // parity: sources.check
                if let wanted = model.wantedCheck {
                    OutdatedNotice(error: .Challenge(url: wanted.url), loadedAt: nil, text: T.everything.needsCheck(sources: wanted.sources.joined(separator: ", "))) { await search() }.padding(.top, 8)
                }
                if let error = model.error {
                    ErrorView(error: error) { await search() }.padding(.top, 60)
                } else if model.items.isEmpty, model.hasLoaded, !model.isLoading, model.cursor == nil {
                    ContentUnavailableView {
                        Label(T.search.noResults, systemImage: "magnifyingglass")
                    } description: {
                        if let text = noResultsText(leadingFilter: tracker.leadingFilter, chosen: filters, query: query, hiddenCount: UInt32(model.hidden.count)) { Text(text) }
                    } actions: {
                        // What decides which filters there are was chosen before.
                        if filters.keys.contains(where: { $0 != tracker.leadingFilter }) {
                            PillButton(title: T.search.removeFilters) { filters = filters.filter { $0.key == tracker.leadingFilter } }
                        }
                    }
                    .readableInCenter()
                    .padding(.top, 60)
                } else if model.items.isEmpty {
                    PlaceholderView(shape: .placeholderShape(.rows)).padding(.top, 8)
                } else {
                    SeriesList(items: app.withoutHidden(model.items), layout: .rows, section: "results")
                        .opacity(model.isLoading && model.cursor == nil ? 0.6 : 1)
                }
                // Also when all that came so far is hidden.
                if model.error == nil, let cursor = model.cursor {
                    MoreView(batch: cursor, isLoading: model.isLoading, error: model.moreError) { await model.loadMore(tracker, app.core, query: query, filters: filters) }
                }
                if let note = model.notice, !model.isLoading {
                    Text(note).font(.footnote).foregroundStyle(palette.muted).multilineTextAlignment(model.items.isEmpty ? .center : .leading)
                        .frame(maxWidth: .infinity, alignment: model.items.isEmpty ? .center : .leading).padding(Sizes.margin)
                }
                if model.error == nil, model.cursor == nil { HiddenButton(items: model.hidden) }
            }
        }
        .environment(\.showsCovers, showsCovers)
        .environment(\.perform, ActionHandler(open: { screen in
            if case .series(let id, _, _) = screen {
                if let items = model.copies[id] { return openCopies = SeriesCopies(id: id, items: items) }
                found()
            }
            perform.open(screen)
        }, openURL: perform.openURL, openSheet: perform.openSheet))
        .toolbar {
            if hasSources { ToolbarItem(placement: .topBarTrailing) {
                LayoutMenu(showsCovers: $showsCovers) {
                    // parity: search.hide-library
                    if app.library != nil { Toggle(T.search.hideSeriesInYourLibrary, systemImage: "eye.slash", isOn: $settings.options.hidesLibraryInSearch) }
                    HiddenButton(items: model.hidden, isInMenu: true)
                }
            } }
        }
        .scrollDismissesKeyboard(.immediately)
        .themedBackground(palette)
        // Some sources have more to choose from once they were searched.
        // And closing the sheet can leave those of a source that wasn't applied.
        .task(id: FilterLoadKey(value: leadingFilterValue, generation: app.contentRevision, isEditing: editsFilters && tracker.leadingFilter != nil)) { await model.loadFilters(tracker, app.core, chosen: filters) }
        .task(id: SearchRequest(query: query, filters: filters, generation: app.contentRevision, hidesLibrary: settings.hidesLibraryInSearch)) {
            // Wait for a pause in typing.
            if model.hasLoaded { try? await Task.sleep(for: .milliseconds(300)) }
            if !Task.isCancelled { await search() }
        }
        .sheet(item: $openCopies) { copies in
            CopiesSheet(copies: copies) {
                found()
                perform.open(.series(id: $0.id, preview: $0, source: nil))
            }
            .environment(\.palette, palette)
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
