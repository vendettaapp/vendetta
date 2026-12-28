import SwiftUI
import VendettaCore

/// The search tab.
struct SearchScreen: View {
    let tracker: Tracker
    @State private var query = ""
    @State private var filters: [String: FilterValue] = [:]
    @State private var recent: [RecentSearch] = []
    @State private var model = SearchModel()
    @State private var isSearching = false
    @State private var hasStarted = false
    @Environment(AppModel.self) private var app
    @Environment(\.perform) private var perform

    var body: some View {
        ResultsView(tracker: tracker, model: model, query: query, filters: $filters, open: { (query, filters) = ($0.query, $0.filters) }, found: addRecentSearch)
            .tabTitle(T.search.search, tracker: tracker)
            .searchable(text: $query, isPresented: $isSearching, placement: .navigationBarDrawer(displayMode: .always), prompt: model.hint(tracker, filters: filters) ?? tracker.searchPlaceholder ?? T.search.onTracker(tracker: tracker.name))
            .searchSuggestions { if query.isEmpty, !recent.isEmpty { suggestions } }
            .onSubmit(of: .search, addRecentSearch)
            .task(id: query) { await openPastedLink() }
            .onChange(of: app.requestedQuery, initial: true) {
                guard let asked = app.requestedQuery else { return }
                (query, app.requestedQuery) = (asked, nil)
            }
            .onAppear(perform: start)
            .autocorrectionDisabled()
    }
}

// parity: search.recent, search.address
extension SearchScreen {
    /// A link that was pasted opens its series. One that is being typed isn't opened before its end.
    private func openPastedLink() async {
        guard query.contains("/"), (try? await Task.sleep(for: .seconds(0.6))) != nil, let found = try? await app.core.findSeriesByUrl(address: query, tracker: tracker.id), !Task.isCancelled else { return }
        query = ""
        if found.tracker == tracker.id { perform.open(.series(id: found.series, preview: nil, source: nil)) } else { app.show(found.series, of: found.tracker) }
    }

    private var suggestions: some View {
        SwiftUI.Section {
            ForEach(recent, id: \.self) { search in
                Button { show(search) } label: {
                    Label {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(search.title)
                            if let detail = search.detail { Text(detail).font(.footnote).foregroundStyle(.secondary) }
                        }
                        .lineLimit(1)
                    } icon: { Image(systemName: "clock") }
                }
                .swipeActions { Button(T.common.remove, role: .destructive) { removeSearch(search) }.tint(.red) }
            }
        } header: {
            HStack {
                Text(T.search.recent)
                Spacer()
                Button(T.common.clear) { removeSearch(nil) }.font(.footnote)
            }
        }
    }

    private func show(_ search: RecentSearch) {
        (query, filters) = (search.query, search.filters)
        // Without words these suggestions would stay in front of the results.
        if query.isEmpty { isSearching = false }
    }

    /// The first time with the search that was chosen for it, unless something else was asked for.
    private func start() {
        if !hasStarted, query.isEmpty, filters.isEmpty, app.requestedQuery == nil, let first = app.core.logErrors({ try $0.searchHistory(tracker: tracker.id) })?.defaultSearch() { (query, filters) = (first.query, first.filters) }
        hasStarted = true
        reload()
    }
    private func reload() { recent = app.core.logErrors { try $0.searchHistory(tracker: tracker.id) }?.recent ?? [] }
    private func addRecentSearch() {
        app.core.logErrors { try $0.addRecentSearch(tracker: tracker.id, query: query, filters: filters, available: model.available) }
        reload()
    }
    private func removeSearch(_ search: RecentSearch?) {
        app.core.showErrors { try $0.removeRecentSearch(tracker: tracker.id, search: search) }
        reload()
    }
}
