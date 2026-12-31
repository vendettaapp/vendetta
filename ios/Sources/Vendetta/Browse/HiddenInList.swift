import SwiftUI
import VendettaCore

/// Says how many series the settings hide of a list, and shows them.
// parity: page.hidden-count
struct HiddenButton: View {
    let items: [SeriesItem]
    var isInMenu = false
    @Environment(\.perform) private var perform

    var body: some View {
        if !items.isEmpty {
            if isInMenu {
                Button(T.hiding.count(items.count), systemImage: "eye.slash", action: open)
            } else {
                Button(action: open) { Text(T.hiding.count(items.count)).font(.footnote.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44).contentShape(.rect) }
            }
        }
    }

    private func open() { perform.open(.hidden(items)) }
}

/// The series that the settings hide of a list, each with the reason.
struct HiddenInListScreen: View {
    let tracker: Tracker
    let items: [SeriesItem]
    @State private var isChanging = false
    @Environment(\.palette) private var palette

    var body: some View {
        ScrollView { SeriesList(items: items, layout: .rows, section: "hidden").padding(.vertical, 8) }
            .themedBackground(palette)
            .navigationTitle(T.categories.hiddenSeries)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .topBarTrailing) { Button(T.hiding.change, systemImage: "slider.horizontal.3") { isChanging = true } } }
            .sheet(isPresented: $isChanging) {
                NavigationStack {
                    HiddenSeriesScreen(tracker: tracker)
                        .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { isChanging = false } } }
                }
                .modifier(UndoBar(bottom: 8))
            }
    }
}
