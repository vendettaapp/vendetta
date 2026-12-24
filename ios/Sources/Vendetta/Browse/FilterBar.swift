import SwiftUI
import VendettaCore

/// Sorting, and what is currently filtered, above the results.
struct FilterBar: View {
    let available: [Filter]
    @Binding var filters: [String: FilterValue]
    let tracker: Tracker
    let query: String
    /// Shows a saved search, where there are any.
    let open: ((SavedSearch) -> Void)?
    let edit: () -> Void
    @State private var saved: [SavedSearch] = []
    @State private var isNaming = false
    @State private var name = ""
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        Sideways {
            HStack(spacing: 8) {
                Button(action: edit) {
                    chip {
                        Image(systemName: "line.3.horizontal.decrease")
                        Text(T.filters.filters)
                    }
                }
                .disabled(available.isEmpty)
                if open != nil { savedSearches }
                // The first choice is worth having one tap away; it is normally the sort order.
                if case .select(let id, let title, let options)? = available.first {
                    Menu {
                        Picker(title, selection: selection(id, options)) {
                            ForEach(options, id: \.id) { Text($0.title).tag($0.id) }
                        }
                    } label: {
                        chip {
                            Image(systemName: "arrow.up.arrow.down")
                            Text(options.first { $0.id == selection(id, options).wrappedValue }?.title ?? title)
                        }
                    }
                }
                ForEach(chosenFilters(available: available, values: filters), id: \.self) { entry in
                    Button { filters = withoutFilter(values: filters, chosen: entry) } label: {
                        chip(on: true) {
                            Text(entry.text)
                            Image(systemName: "xmark").font(.caption2.bold())
                        }
                    }
                    .accessibilityLabel(T.common.removeNamed(name: entry.text))
                }
            }
            .buttonStyle(.plain)
        }
        .padding(.vertical, 8)
        .onAppear(perform: reload)
        .naming(T.filters.saveSearch, isPresented: $isNaming, name: $name) { name in
            app.core.attempt { try $0.saveSearch(tracker: tracker.id, search: SavedSearch(name: name, query: query, filters: filters)) }
            reload()
        }
    }

    private func reload() { saved = (try? app.core.searches(tracker: tracker.id).saved) ?? [] }

    /// Searches that were kept, with everything that was chosen.
    // parity: search.saved
    private var savedSearches: some View {
        Menu {
            ForEach(saved, id: \.name) { search in Button(search.name, systemImage: "magnifyingglass") { open?(search) } }
            Divider()
            Button(T.filters.saveThisSearch, systemImage: "plus") {
                name = query
                isNaming = true
            }
            .disabled(query.isEmpty && filters.isEmpty)
            if !saved.isEmpty {
                Menu(T.common.remove, systemImage: "trash") {
                    ForEach(saved, id: \.name) { search in
                        Button(search.name, role: .destructive) {
                            app.core.attempt { try $0.removeSavedSearch(tracker: tracker.id, name: search.name) }
                            reload()
                        }
                    }
                }
            }
        } label: {
            chip(on: saved.contains { $0.query == query && $0.filters == filters }) { Image(systemName: "bookmark") }
        }
        .accessibilityLabel(T.filters.savedSearches)
    }

    private func chip(on: Bool = false, @ViewBuilder _ content: () -> some View) -> some View {
        HStack(spacing: 6, content: content)
            .chip(on: on, palette: palette)
    }

    private func selection(_ id: String, _ options: [FilterOption]) -> Binding<String> {
        Binding {
            if case .select(let value)? = filters[id] { value } else { options.first?.id ?? "" }
        } set: { filters[id] = $0 == options.first?.id ? nil : .select(value: $0) }
    }
}
