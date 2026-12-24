import SwiftUI
import VendettaCore

// parity: page.add-section
struct AddSectionScreen: View {
    let tracker: Tracker
    let ref: PageRef
    @State private var error: CoreError?
    @State private var known = Remembered<Int, [SectionOffer]>()
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let offers = known.value(for: app.pageChanges) { (try? app.core.sectionsToAdd(tracker: tracker.id, page: ref)) ?? [] }
        // In the order they come.
        let places = offers.reduce(into: [String]()) { if !$0.contains($1.place) { $0.append($1.place) } }
        return ThemedList {
            SwiftUI.Section {
                NavigationLink(T.pageEditor.fromASearch) { SearchSectionScreen(tracker: tracker, ref: ref, done: { dismiss() }) }
                NavigationLink(T.pageEditor.fromCode) { SectionScreen(tracker: tracker, ref: ref, part: nil) { dismiss() } }
            }
            ForEach(places, id: \.self) { place in
                SwiftUI.Section(place) {
                    ForEach(offers.filter { $0.place == place }, id: \.self) { offer in
                        if case .search(let query, let filters, _) = offer.source {
                            NavigationLink(offer.title) { SearchSectionScreen(tracker: tracker, ref: ref, title: offer.title, query: query, filters: filters, done: { dismiss() }) }
                        } else {
                            Button(offer.title) {
                                do {
                                    try app.core.addSection(tracker: tracker.id, page: ref, title: offer.title, source: offer.source)
                                    app.pageChanged()
                                    dismiss()
                                } catch { self.error = error.core }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle(T.pageEditor.addASection2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } } }
        .alert(for: $error)
        .task {
            // What the others have is only known once they were loaded.
            for tab in tracker.tabs where tab.page.id != ref.id && app.core.cachedPage(tracker: tracker.id, page: tab.page) == nil {
                if (try? await app.core.page(tracker: tracker.id, page: tab.page)) != nil { app.pageChanged() }
            }
        }
    }
}

private struct SearchSectionScreen: View {
    let tracker: Tracker
    let ref: PageRef
    @State var title = ""
    @State var query = ""
    @State var filters: [String: FilterValue] = [:]
    let done: () -> Void
    @State private var layout = SearchLayout.covers
    @State private var available: [Filter] = []
    @State private var isFiltering = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedForm {
            SwiftUI.Section { LabeledContent(T.pageEditor.title) { TextField(T.pageEditor.mySection, text: $title).multilineTextAlignment(.trailing) } }
            SwiftUI.Section {
                LabeledContent(T.pageEditor.searchFor) { TextField(T.pageEditor.anything, text: $query).multilineTextAlignment(.trailing).autocorrectionDisabled() }
                Button { isFiltering = true } label: {
                    LabeledContent(T.pageEditor.filters, value: filters.isEmpty ? T.pageEditor.none : "\(filters.count)").contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(available.isEmpty)
            }
            SwiftUI.Section {
                Picker(T.pageEditor.showAs, selection: $layout) { ForEach(SearchLayout.allCases, id: \.self) { Text(Texts.said($0.label())).tag($0) } }
            } footer: { if layout == .grid { Text(T.pageEditor.itGoesOnForAs) } }
        }
        .navigationTitle(T.pageEditor.fromASearch2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(T.common.add) {
                    do {
                        try app.core.addSection(tracker: tracker.id, page: ref, title: title, source: .search(query: query, filters: filters, layout: layout))
                        app.pageChanged()
                        done()
                    } catch { self.error = error.core }
                }
                .disabled(query.isEmpty && filters.isEmpty)
            }
        }
        .sheet(isPresented: $isFiltering) {
            FilterSheet(available: available, filters: $filters, leading: tracker.leadingFilter, load: { chosen in
                if let more = try? await app.core.searchFilters(tracker: tracker.id, chosen: chosen) { available = more }
            })
            .environment(\.palette, palette).tint(palette.link)
        }
        .task { available = (try? await app.core.searchFilters(tracker: tracker.id, chosen: filters)) ?? [] }
        .alert(for: $error)
    }
}
