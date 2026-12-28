import SwiftUI
import VendettaCore

extension SeriesItem: Identifiable {}

/// Opens a series, with its cover growing into the next screen.
struct SeriesButton<Label: View>: View {
    let item: SeriesItem
    let section: String
    /// Not while several are being picked.
    var hasMenu = true
    /// Goes on reading instead, where there is something to read. Its page then waits in the menu.
    var continuesOnTap = false
    @ViewBuilder let label: Label
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        let page = { perform.series(item, from: "\(section)/\(item.id)") }
        Button { if continuesOnTap, app.isLinked(item.id) { Task { if await !app.continueReading(item) { page() } } } else { page() } } label: { label }
            .buttonStyle(PressStyle())
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .seriesMenu(item) { if hasMenu { SeriesMenu(item: item, openPage: continuesOnTap && app.isLinked(item.id) ? page : nil) } }
    }
}

extension View {
    /// A menu for something about a series, with what it is about above it where the page knows it.
    func seriesMenu(_ item: SeriesItem?, @ViewBuilder menu: @escaping () -> some View) -> some View { modifier(LongPressMenu(item: item, menu: menu)) }
}

private struct LongPressMenu<Items: View>: ViewModifier {
    let item: SeriesItem?
    @ViewBuilder let menu: () -> Items
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        if let item {
            content.contextMenu(menuItems: menu) {
                SeriesSummary(item: item, app: app, palette: palette).padding(Sizes.margin).frame(width: 320, alignment: .leading).background(palette.card)
            }
        } else { content.contextMenu(menuItems: menu) }
    }
}

/// What a series is about, such as above the menu that opens when it is held.
// parity: page.glance
struct SeriesSummary: View {
    let item: SeriesItem
    /// Why it is shown, where the item doesn't say so itself.
    var reason: String?
    /// Handed over, because it stands outside of the page.
    let app: AppModel
    let palette: Palette
    /// From the series' page, when the list knew too little.
    @State private var fetched: SeriesOverview?
    @State private var failure: String?

    var body: some View {
        // The system measures a preview only once. What is still to come takes its room from the start.
        let cached = app.tracker.map { app.core.seriesOverview(tracker: $0.id, item: item) }
        let glance = fetched ?? cached
        let hasPlaceholder = cached?.isPartial == true || fetched != nil
        let isLoading = hasPlaceholder && fetched == nil && failure == nil
        VStack(alignment: .leading, spacing: Sizes.gap) {
            HStack(alignment: .top, spacing: Sizes.gap) {
                Cover(url: item.cover, width: 92, isMature: item.mature)
                VStack(alignment: .leading, spacing: 6) {
                    Text(item.title).font(.headline).foregroundStyle(palette.text).lineLimit(3).fixedSize(horizontal: false, vertical: true)
                    ZStack(alignment: .topLeading) {
                        if hasPlaceholder { summaryFacts(score: "8.0", lines: ["Manhwa · Releasing · Chapter 100", "Shounen, Action, Adventure, Fantasy"]).placeholder(isShown: isLoading) }
                        if !isLoading { summaryFacts(score: glance?.score, lines: [glance?.facts, glance?.genres].compactMap(\.self)) }
                    }
                }
            }
            // Across the whole width, because the titles that it names are often long.
            if let reason = reason ?? glance?.reason { Text(reason).font(.subheadline.weight(.medium)).foregroundStyle(palette.link).fixedSize(horizontal: false, vertical: true) }
            ZStack(alignment: .topLeading) {
                if hasPlaceholder { description(String(repeating: "description ", count: 32)).placeholder(isShown: isLoading) }
                if !isLoading, let text = glance?.description { description(text) }
                if let failure { Text(failure).font(.footnote).foregroundStyle(palette.muted) }
            }
        }
        .environment(app).environment(\.palette, palette)
        .task {
            guard cached?.isPartial == true, let tracker = app.tracker?.id else { return }
            do { fetched = try await app.core.fetchSeriesOverview(tracker: tracker, item: item) } catch { if !error.isCancellation { failure = error.core.short } }
        }
    }

    private func summaryFacts(score: String?, lines: [String]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if let score { Label(score, systemImage: "star.fill").labelStyle(TightLabel()).font(.subheadline.weight(.semibold).monospacedDigit()).foregroundStyle(palette.star) }
            ForEach(lines, id: \.self) { Text($0).font(.footnote).foregroundStyle(palette.muted).lineLimit(3).fixedSize(horizontal: false, vertical: true) }
        }
    }
    private func description(_ text: String) -> some View { Text(text).font(.footnote).foregroundStyle(palette.text).lineLimit(8) }
}

private extension View {
    /// Gray bars in place of the words. Hidden, it still takes its room.
    func placeholder(isShown: Bool) -> some View { redacted(reason: .placeholder).opacity(isShown ? 0.5 : 0).accessibilityHidden(true) }
}

/// What can be done with a series without opening its page. The same wherever one can be held.
// parity: page.menu
struct SeriesMenu: View {
    let item: SeriesItem
    /// Where a tap reads.
    var openPage: (() -> Void)?
    @Environment(AppModel.self) private var app
    @Environment(\.selectSeries) private var select
    @Environment(\.isInContinueRow) private var isInContinueRow

    var body: some View {
        if let openPage { Button(T.library.openPage, systemImage: "book", action: openPage) } else { ContinueButton(item: item) }
        if let library = app.library, let options = app.tracker?.tracking {
            if let entry = library.entry(item.id) {
                // parity: library.next-read
                if let next = entry.nextChapterStep() { Button(next.label, systemImage: "checkmark") { library.set(next.tracking, for: entry.item) } }
                StatusPicker(entry: entry, library: library, options: options)
                Button(T.library.categories2, systemImage: "folder") { app.itemToCategorize = entry.item }
                let isPinned = library.isPinned(entry.item.id)
                Button(isPinned ? T.library.unpin : T.library.pin, systemImage: isPinned ? "pin.slash" : "pin") { withAnimation(.snappy) { library.setPinned(entry.item.id, !isPinned) } }
                if let select { Button(T.library.select, systemImage: "checkmark.circle") { select(item.id) } }
                if isInContinueRow { Button(T.library.removeFromRow, systemImage: "eye.slash") { app.setAside(item) } }
                RemoveButton(T.library.remove) { app.itemToRemove = entry.item }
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
    /// Above the library, which can leave a series out of this row.
    @Entry var isInContinueRow = false
}

/// Opens what the menu of a series asks for.
struct SeriesMenuSheets: ViewModifier {
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        @Bindable var app = app
        content
            .sheet(item: $app.itemToCategorize) { if let library = app.library { CategoryPicker(library: library, series: [library.entry($0.id)?.item.id ?? $0.id]).environment(\.palette, palette) } }
            .alert(app.itemToRemove.map { T.library.removeQuestion(title: $0.title) } ?? "", isPresented: Binding(get: { app.itemToRemove != nil }, set: { if !$0 { app.itemToRemove = nil } }), presenting: app.itemToRemove) { item in
                RemoveButtons(tracker: app.tracker?.id ?? "", series: [item.id]) { app.library?.set(nil, for: item) }
                Button(T.common.cancel, role: .cancel) {}
            } message: { _ in Text(T.library.removeText(tracker: app.tracker?.site ?? "")) }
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
