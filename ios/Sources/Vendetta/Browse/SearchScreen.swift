import SwiftUI
import VendettaCore

/// The search tab.
struct SearchScreen: View {
    let tracker: Tracker
    @State private var query = ""
    @State private var filters: [String: FilterValue] = [:]
    @State private var recent: [String] = []
    @Environment(AppModel.self) private var app
    @Environment(\.perform) private var perform

    var body: some View {
        ResultsView(tracker: tracker, query: query, filters: $filters, open: { (query, filters) = ($0.query, $0.filters) }, found: remember)
            .tabTitle(T.search.search, tracker: tracker)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: tracker.searchPlaceholder ?? T.search.onTracker(tracker: tracker.name))
            .searchSuggestions { if query.isEmpty, !recent.isEmpty { suggestions } }
            .onSubmit(of: .search, remember)
            .task(id: query) { await openAddress() }
            .onAppear(perform: reload)
            .autocorrectionDisabled()
    }
}

// parity: search.recent, search.address
extension SearchScreen {
    /// A link that was pasted opens its series. Whoever types one gets to its end.
    private func openAddress() async {
        guard query.contains("/"), (try? await Task.sleep(for: .seconds(0.6))) != nil, let found = try? app.core.seriesAt(address: query, tracker: tracker.id) else { return }
        query = ""
        if found.tracker == tracker.id { perform.open(.series(id: found.series, preview: nil, source: nil)) } else { app.show(found.series, of: found.tracker) }
    }

    private var suggestions: some View {
        SwiftUI.Section {
            ForEach(recent, id: \.self) { text in
                Button { query = text } label: { Label(text, systemImage: "clock") }
                    .swipeActions { Button(T.common.remove, role: .destructive) { forget(text) }.tint(.red) }
            }
        } header: {
            HStack {
                Text(T.search.recent)
                Spacer()
                Button(T.common.clear) { forget(nil) }.font(.footnote)
            }
        }
    }

    private func reload() { recent = (try? app.core.searches(tracker: tracker.id).recent) ?? [] }
    private func remember() {
        try? app.core.rememberSearch(tracker: tracker.id, query: query)
        reload()
    }
    private func forget(_ text: String?) {
        app.core.attempt { try $0.forgetSearch(tracker: tracker.id, query: text) }
        reload()
    }
}
