import SwiftUI
import VendettaCore

// parity: series.tabs, series.about
struct SeriesScreen: View {
    let tracker: Tracker
    let id: String
    let preview: SeriesItem?

    @State private var info: SeriesInfo?
    @State private var model = PageModel()
    @State private var error: CoreError?
    @State private var tab = ""
    @State private var showsTitle = false
    @State private var refreshes = 0
    @State private var links: [SourceLink] = []
    @State private var isLinking = false
    @State private var isCategorizing = false
    @State private var showsCovers = false
    @State private var showsOthers = false
    @State private var isNoting = false
    @State private var isNaming = false
    /// There is somewhere else to track it.
    @State private var hasOthers = false
    @State private var options = SeriesOptions(isPrivate: false, isQuiet: false, ready: .off, note: "", title: "")
    @State private var selection = ChapterSelection()
    @State private var start = ReadingStart()
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize

    /// What the library and everything else on this device calls it. An address can have another name for it.
    private var key: String { info?.id ?? id }

    var body: some View {
        ScrollViewReader { proxy in
            screen.environment(\.goToRow) { row in withAnimation(.snappy) { proxy.scrollTo(row, anchor: .center) } }
        }
    }

    private var screen: some View {
        RefreshingScroll {
            refreshes += 1
            await load()
        } content: {
            VStack(alignment: .leading, spacing: 20) {
                if let page = model.page {
                    // What it is, then what can be done with it. Links wait in the menu.
                    let top = model.sections.filter { $0.section.tab == nil && !isActions($0) }
                    let isIntroduction = { (section: SectionModel) in if case .numbers? = section.content { true } else { section === top.first } }
                    ForEach(top.filter(isIntroduction), id: \.section.id) { section in
                        if case .numbers(let set)? = section.content, set.layout == .strip { StatRow(stats: set.items) } else { SectionView(model: section) }
                    }
                    if let info { MainActions(tracker: tracker, item: item(info), start: selection.isOn ? nil : start) }
                    if !options.note.isEmpty { NoteBox(note: options.note) { isNoting = true } }
                    ForEach(top.filter { !isIntroduction($0) }, id: \.section.id) { SectionView(model: $0, isLast: false) }
                    if !page.tabs.isEmpty { tabs(page.tabs) }
                    let parts = model.sections.filter { $0.section.tab == tab }
                    ForEach(parts, id: \.section.id) { SectionView(model: $0, isLast: $0 === parts.last) }
                } else {
                    // As the page will have it, so that nothing jumps.
                    if let preview { ComponentView(component: seriesPreview(item: preview), section: "header") }
                    if let error {
                        ErrorView(error: error) { await load() }
                    } else {
                        SeriesPlaceholder(hasNumbers: UserDefaults.standard.object(forKey: "numbers \(tracker.id)") as? Bool, hasButton: tracker.tracking != nil)
                    }
                }
            }
            .padding(.vertical, 12)
            .background(alignment: .top) { if !palette.style.hasGlow, palette.style.header != .overlap || typeSize.isAccessibilitySize { backdrop } }
        }
        .environment(\.seriesItem, info.map(item))
        .environment(\.seriesInfo, info).environment(\.previewCover, preview?.cover)
        .environment(\.refreshes, refreshes)
        .environment(\.showCovers, info == nil ? nil : { showsCovers = true })
        .environment(\.sourceLinks, links)
        .environment(\.linkSource) { isLinking = true }
        .environment(selection)
        .environment(start)
        .fullScreenCover(item: $start.reading) { ReaderScreen(model: $0) }
        .navigationBarBackButtonHidden(selection.isOn)
        .toolbar(selection.isOn ? .hidden : .automatic, for: .tabBar)
        .safeAreaInset(edge: .bottom) { if selection.isOn { ChapterSelectionBar(selection: selection) } }
        .toolbar { if selection.isOn { picking } else { usual } }
        .sheet(isPresented: $isCategorizing) { if let library = app.library { CategoryPicker(library: library, series: [key]).environment(\.palette, palette) } }
        .sheet(isPresented: $isNoting) { NoteEditor(note: option(\.note)).environment(\.palette, palette) }
        .modifier(OwnTitle(isPresented: $isNaming, info: info, own: option(\.title)))
        .sheet(isPresented: $showsOthers, onDismiss: reloadLinks) { if let info { OtherTrackersScreen(tracker: tracker, item: item(info)) } }
        .sheet(isPresented: $isLinking) { if let info { LinkSourceScreen(info: info, linked: add) } }
        .fullScreenCover(isPresented: $showsCovers) {
            CoverViewer(tracker: tracker, series: key, title: info?.title ?? "", current: info?.cover) {
                if let cached = app.core.cachedSeries(tracker: tracker.id, id: id) { show(cached.value) }
            }
        }
        .onChange(of: key, initial: true, reloadLinks)
        .onAppear(perform: reloadLinks)
        // Another setting can change what is on it, such as comments.
        .onChange(of: app.generation) { if let cached = app.core.cachedSeries(tracker: tracker.id, id: id) { show(cached.value, again: true) } }
        .onChange(of: app.covers) { if let cached = app.core.cachedSeries(tracker: tracker.id, id: id) { show(cached.value) } }
        .themedBackground(palette)
        .navigationTitle(showsTitle ? info?.title ?? preview?.title ?? "" : "")
        .navigationBarTitleDisplayMode(.inline)
        .modifier(TitleAfterHeader(shown: $showsTitle))
        .task { await load() }
    }

    @ToolbarContentBuilder private var usual: some ToolbarContent {
        if info != nil { ToolbarItem(placement: .topBarTrailing) { more } }
        if #available(iOS 26, *) { ToolbarSpacer(.fixed, placement: .topBarTrailing) }
        if info != nil {
            ToolbarItem(placement: .topBarTrailing) {
                SourcesButton(links: links, link: { isLinking = true }, prefer: add, unlink: remove)
            }
        }
    }
    /// The same as in the library.
    @ToolbarContentBuilder private var picking: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) { Button(selection.isAll ? T.series.selectNone : T.series.selectAll) { selection.toggleAll() } }
        ToolbarItem(placement: .principal) { Text(T.counts.selectedChapters(selection.ids.count)).font(.headline).monospacedDigit() }
        ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { withAnimation(.snappy) { selection.end() } } }
    }

    private var isTracked: Bool { app.library?.entry(key) != nil }
    private func isActions(_ section: SectionModel) -> Bool { if case .buttons? = section.content { true } else { false } }
    /// The tracker's own, such as its website and sharing.
    private var buttons: [ActionButton] {
        model.sections.flatMap { section -> [ActionButton] in
            if section.section.tab == nil, case .buttons(let set)? = section.content { set.buttons } else { [] }
        }
    }
    private var more: some View {
        Menu {
            if isTracked { Button(T.series.categories, systemImage: "folder") { isCategorizing = true } }
            Button(options.note.isEmpty ? T.series.addANote : T.series.editNote, systemImage: "note.text") { isNoting = true }
            Button(T.series.ownTitle, systemImage: "character.cursor.ibeam") { isNaming = true }
            if hasOthers { Button(tracker.isBuiltIn ? T.series.linkToATracker : T.series.otherTrackers, systemImage: "arrow.triangle.2.circlepath") { showsOthers = true } }
            if !links.isEmpty { DownloadMenu(tracker: tracker.id, series: key, start: start, ready: option(\.ready)) }
            // parity: series.private, series.quiet
            SwiftUI.Section {
                Toggle(T.series.readPrivately, systemImage: "eye.slash", isOn: option(\.isPrivate))
                if isTracked, settings.notifiesChapters { Toggle(T.series.noNotifications, systemImage: "bell.slash", isOn: option(\.isQuiet)) }
            }
            ForEach(Array(buttons.enumerated()), id: \.offset) { _, button in
                Button(button.title, systemImage: symbol(button.icon) ?? "arrow.up.right") { perform(button.action) }
            }
            if !isTracked, let info { SwiftUI.Section { HideButton(item: item(info)) { dismiss() } } }
        } label: { Label(T.common.more, systemImage: "ellipsis") }
    }

    private func option<Value>(_ path: WritableKeyPath<SeriesOptions, Value>) -> Binding<Value> {
        Binding(get: { options[keyPath: path] }, set: { value in
            options[keyPath: path] = value
            app.core.attempt { try $0.setSeriesOptions(tracker: tracker.id, series: key, options: options) }
            if path == \SeriesOptions.title { app.coversChanged() }
            if path == \SeriesOptions.ready { app.downloads.keepReady(tracker.id) }
        })
    }

    private func reloadLinks() {
        links = (try? app.core.sourceLinks(tracker: tracker.id, series: key)) ?? []
        hasOthers = (try? app.core.otherTrackers(tracker: tracker.id, series: key))?.isEmpty == false
        if let known = try? app.core.seriesOptions(tracker: tracker.id, series: key) { options = known }
    }
    private func relinked() {
        app.linksChanged()
        reloadLinks()
        // Trackers without chapter lists show the one of the source.
        if let cached = app.core.cachedSeries(tracker: tracker.id, id: id) { show(cached.value) }
        refreshes += 1
    }
    private func add(_ link: SourceLink) {
        app.core.attempt { try $0.linkSource(tracker: tracker.id, series: key, link: link) }
        relinked()
    }
    private func remove(_ link: SourceLink) {
        app.core.attempt { try $0.unlinkSource(tracker: tracker.id, series: key, link: link) }
        relinked()
    }

    private func item(_ info: SeriesInfo) -> SeriesItem {
        SeriesItem(id: info.id, title: info.title, originalTitle: nil, otherTitles: info.altTitles, cover: info.cover, subtitle: preview?.subtitle, description: nil, badges: [],
                   stats: [], tags: [], genres: info.genres, chapter: info.latestChapter, by: [], updatedAt: nil, kind: preview?.kind, status: preview?.status, score: preview?.score, note: nil, change: nil, rank: nil, relation: nil, mature: info.mature, progress: nil, facets: preview?.facets ?? [:])
    }

    /// The cover again, large and blurred, behind the header.
    private var backdrop: some View {
        RemoteImage(info?.cover ?? preview?.cover, size: 60)
            .frame(height: 460)
            .blur(radius: 40, opaque: true)
            .overlay { palette.background.opacity(0.55) }
            .mask { LinearGradient(colors: [.black, .black, .clear], startPoint: .top, endPoint: .bottom) }
            .ignoresSafeArea(edges: .horizontal)
            .stretches()
            .offset(y: -150)
            .padding(.bottom, -150)
            .allowsHitTesting(false)
    }

    private func tabs(_ choices: [Choice]) -> some View {
        Group {
            if palette.style.tabs == .slider, !palette.style.isTinted {
                Picker("", selection: $tab.animation(.snappy)) {
                    ForEach(choices, id: \.id) { Text($0.title).tag($0.id) }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, Sizes.margin)
            } else {
                ScrollViewReader { bar in
                    Sideways(margin: palette.style.tabs == .folder ? 0 : Sizes.margin) { ChoiceBar(choices: choices, look: palette.style.tabs, isLarge: true, selected: $tab.animation(.snappy)) }
                        .background(palette.style.tabs == .folder ? palette.card : .clear)
                        .onChange(of: tab, initial: true) { withAnimation(.snappy) { bar.scrollTo(tab, anchor: .center) } }
                }
            }
        }
    }

    private func load() async {
        if model.page == nil, let cached = app.core.cachedSeries(tracker: tracker.id, id: id) {
            show(cached.value)
            if cached.ageSeconds < 60 { return }
        }
        do {
            show(try await app.core.series(tracker: tracker.id, id: id))
            error = nil
        } catch {
            if !error.isCancellation, model.page == nil { self.error = error.core }
        }
    }

    private func show(_ series: SeriesPage, again: Bool = false) {
        info = series.info
        guard again || model.page != series.page else { return }
        model.show(series.page, PageRef(id: "series", title: nil, params: [:]), tracker, app.core)
        // The next one is likely to be the same.
        let hasNumbers = model.sections.contains { if $0.section.tab == nil, case .numbers? = $0.content { true } else { false } }
        UserDefaults.standard.set(hasNumbers, forKey: "numbers \(tracker.id)")
        if !series.page.tabs.contains(where: { $0.id == tab }) { tab = series.page.tabs.first?.id ?? "" }
    }
}

/// Shows the navigation title once the header has scrolled away.
private struct TitleAfterHeader: ViewModifier {
    @Binding var shown: Bool

    func body(content: Content) -> some View {
        if #available(iOS 18, *) {
            content.onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top > 150 } action: { shown = $1 }
        } else {
            content.onAppear { shown = true }
        }
    }
}
