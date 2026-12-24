import SwiftUI
import VendettaCore

extension SeriesItem: Identifiable {}

/// Opens a series, with its cover growing into the next screen.
struct SeriesButton<Label: View>: View {
    let item: SeriesItem
    let section: String
    /// Not while several are being picked.
    var hasMenu = true
    @ViewBuilder let label: Label
    @Environment(\.perform) private var perform

    var body: some View {
        Button { perform.series(item, from: "\(section)/\(item.id)") } label: { label }
            .buttonStyle(PressStyle())
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .contextMenu { if hasMenu { SeriesMenu(item: item) } }
    }
}

/// What can be done with a series without opening its page. The same wherever one can be held.
// parity: page.menu
struct SeriesMenu: View {
    let item: SeriesItem
    @Environment(AppModel.self) private var app
    @Environment(\.selectSeries) private var select

    var body: some View {
        ContinueButton(item: item)
        if let library = app.library, let options = app.tracker?.tracking {
            if let entry = library.entry(item.id) {
                StatusPicker(entry: entry, library: library, options: options)
                Button(T.library.categories2, systemImage: "folder") { app.categorizing = item }
                if let select { Button(T.library.select, systemImage: "checkmark.circle") { select(item.id) } }
                Button(T.library.remove, systemImage: "trash", role: .destructive) { app.removing = item }
            } else {
                if app.tracker?.account != nil {
                    Menu(T.lists.addToLibrary, systemImage: "plus") { AddButtons(item: item, library: library, options: options) }
                }
                Divider()
                HideButton(item: item)
            }
        } else {
            HideButton(item: item)
        }
    }
}

extension EnvironmentValues {
    /// Starts picking several series with this one, where that can be done.
    @Entry var selectSeries: ((String) -> Void)? = nil
}

/// Opens what the menu of a series asks for.
struct SeriesMenuSheets: ViewModifier {
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        @Bindable var app = app
        content
            .sheet(item: $app.categorizing) { if let library = app.library { CategoryPicker(library: library, series: [library.entry($0.id)?.item.id ?? $0.id]).environment(\.palette, palette) } }
            .asking($app.removing, { T.library.removeQuestion(title: $0.title) }, message: T.library.removeText(tracker: app.tracker?.site ?? ""), button: T.common.remove) { app.library?.set(nil, for: $0) }
    }
}

/// Keeps a series out of lists and search. The library's settings bring it back.
// parity: series.hide
struct HideButton: View {
    let item: SeriesItem
    var done: () -> Void = {}
    @Environment(AppModel.self) private var app

    var body: some View {
        Button(T.lists.hideThisSeries, systemImage: "nosign") {
            withAnimation(.snappy) { app.hide(item) }
            done()
        }
    }
}

/// Opens the reader where it was left.
struct ContinueButton: View {
    let item: SeriesItem
    @Environment(AppModel.self) private var app
    @Environment(\.perform) private var perform

    var body: some View {
        if app.isLinked(item.id) {
            Button(T.lists.continueReading, systemImage: "play") {
                // Its page says best why there is nothing to read.
                Task { if await !app.continueReading(item) { perform.series(item, from: "continue") } }
            }
        }
    }
}
