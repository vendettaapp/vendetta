import SwiftUI
import VendettaCore

// parity: series.tabs, series.about
struct SeriesScreen: View {
    let tracker: Tracker
    @State private var model: SeriesModel
    @State private var showsTitle = false
    @State private var width: CGFloat = 0
    /// What it is beside its chapters.
    @State private var isSplit = false
    /// Something is open over a part of it.
    @State private var hasOpenSheet = false
    @State private var isCategorizing = false
    @State private var showsCovers = false
    @State private var showsOthers = false
    @State private var reading: SeriesReadingStatistics?
    @State private var cachedStatistics = Memoized<String, SeriesReadingStatistics?>()
    @State private var isEditingNote = false
    @State private var isEditingTitle = false
    @State private var isEditing = false
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize

    init(tracker: Tracker, id: String, preview: SeriesItem?, app: AppModel) {
        self.tracker = tracker
        _model = State(initialValue: SeriesModel(tracker: tracker, id: id, preview: preview, app: app))
    }

    private var info: SeriesInfo? { model.info }
    private var preview: SeriesItem? { model.preview }
    private var selection: ChapterSelection? { model.chapters?.selection }

    var body: some View { ScrollViewReader { screen($0) } }

    private func screen(_ proxy: ScrollViewProxy) -> some View {
        // On a wide screen, what it is stands beside its chapters. They scroll by themselves there.
        // parity: series.wide
        Group {
            if isSplit, let page = model.page {
                HStack(spacing: 0) {
                    scroll(hasHeader: true) { introduction }.frame(width: min(width * 0.42, 480))
                    scroll { seriesContents(of: page) }
                }
            } else {
                scroll(hasHeader: true) {
                    if let page = model.page {
                        introduction
                        seriesContents(of: page)
                    } else {
                        // As the page will have it, so that nothing jumps.
                        if let preview { ComponentView(component: seriesPreview(item: preview), section: "header") }
                        if let error = model.error {
                            ErrorView(error: error) { await model.load() }
                        } else {
                            SeriesPlaceholder(hasNumbers: model.hadStatistics, hasButton: tracker.tracking != nil)
                        }
                    }
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: {
            width = $0
            arrange()
        }
        .onOpenSheetChange {
            hasOpenSheet = $0
            arrange()
        }
        .overlay(alignment: .bottomTrailing) { if let chapters = model.chapters { ContinuePointButton(model: chapters) } }
        .environment(\.seriesInfo, info).environment(\.previewCover, preview?.cover)
        .environment(\.showCovers, info == nil ? nil : { showsCovers = true })
        .environment(model.chapters)
        .background { if let chapters = model.chapters { ChapterListEffects(model: chapters) { row in withAnimation(.snappy) { proxy.scrollTo(row, anchor: .center) } } } }
        .navigationBarBackButtonHidden(selection != nil)
        .toolbar(selection == nil ? .automatic : .hidden, for: .tabBar)
        .safeAreaInset(edge: .bottom) { if let chapters = model.chapters, let selection { ChapterSelectionBar(model: chapters, selection: selection) } }
        .toolbar { if let selection { selectionToolbar(selection) } else { defaultToolbar } }
        .sheet(isPresented: $isCategorizing) { if let library = app.library { CategoryPicker(library: library, series: [model.key]).environment(\.palette, palette) } }
        .sheet(isPresented: Binding(get: { reading != nil }, set: { if !$0 { reading = nil } })) { if let reading { SeriesReadingScreen(reading: reading).environment(\.palette, palette) } }
        .sheet(isPresented: $isEditingNote) { NoteEditor(note: option(\.note)).environment(\.palette, palette) }
        .sheet(isPresented: $isEditing) { NavigationStack { SeriesPartsScreen(tracker: tracker, series: model.id) }.environment(\.palette, palette) }
        .modifier(CustomTitleAlert(isPresented: $isEditingTitle, info: info, own: option(\.title)))
        .sheet(isPresented: $showsOthers, onDismiss: model.reload) { if let item = model.item { LinkedTrackersScreen(tracker: tracker, item: item) } }
        .sheet(isPresented: Bindable(model.sources).isLinking) { if let item = model.item { LinkSourceScreen(tracker: tracker, item: item, linked: model.sources.link) } }
        .fullScreenCover(isPresented: $showsCovers) {
            CoverViewer(tracker: tracker, series: model.key, title: info?.title ?? "", current: info?.cover, changed: { model.refresh() })
        }
        .onAppear(perform: model.reload)
        .onChange(of: app.linkRevision, model.sourcesChanged)
        .onChange(of: app.contentRevision) { model.refresh(isChanged: true) }
        .onChange(of: app.coverRevision) { model.refresh() }
        .onChange(of: app.pageRevision) { withAnimation(.snappy) { model.refresh() } }
        .onChange(of: settings.customLinks) { model.refresh() }
        // Its list goes, and may come back at another place.
        .onChange(of: model.tab) {
            model.chapters?.isScrolledFar = false
            model.chapters?.selection = nil
        }
        // Not in the list, which is another one after the screen was turned.
        .onDisappear { model.chapters?.selection = nil }
        .themedBackground(palette)
        .navigationTitle(showsTitle ? info?.title ?? preview?.title ?? "" : "")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            await model.load()
            model.markVisited()
        }
    }

    private func arrange() { if !hasOpenSheet { isSplit = width >= 840 } }

    /// A part of the page that scrolls by itself, or all of it.
    private func scroll(hasHeader: Bool = false, @ViewBuilder _ content: () -> some View) -> some View {
        let content = VStack(alignment: .leading, spacing: 20, content: content)
            .padding(.vertical, 12)
            .background(alignment: .top) { if hasHeader, !palette.style.hasGlow, palette.style.header != .overlap || typeSize.isAccessibilitySize { headerBackground } }
        return RefreshingScroll {
            await model.chapters?.refresh()
            await model.load()
        } content: { content }
            .modifier(TitleAfterHeader(shown: hasHeader ? $showsTitle : .constant(false)))
    }

    /// What stands above the tabs: what the series is with its numbers, and the rest. Links wait in the menu.
    private var top: (introduction: [SectionModel], rest: [SectionModel]) {
        let all = model.sections.filter { $0.section.tab == nil && !isActionSection($0) }
        let isIntroduction = { (section: SectionModel) in if case .numbers? = section.content { true } else { section === all.first } }
        return (all.filter(isIntroduction), all.filter { !isIntroduction($0) })
    }

    /// What it is, then what can be done with it.
    @ViewBuilder private var introduction: some View {
        ForEach(top.introduction, id: \.section.id) { section in
            if case .numbers(let set)? = section.content, set.layout == .strip { StatRow(stats: set.items) } else { SectionView(model: section) }
        }
        if let item = model.item { SeriesActions(tracker: tracker, item: item, chapters: model.chapters) }
        if !model.options.note.isEmpty { NoteBox(note: model.options.note) { isEditingNote = true } }
        if let other = model.linkedTrackers.first(where: \.needsChoice) { TrackerMatchPrompt(other: other, chooseMatch: { showsOthers = true }) { model.dismissMatch(other) } }
    }

    /// What there is to read about it, and its chapters.
    @ViewBuilder private func seriesContents(of page: Page) -> some View {
        ForEach(top.rest, id: \.section.id) { SectionView(model: $0, isLast: false) }
        if !page.tabs.isEmpty { tabs(page.tabs) }
        let rest = model.sections.filter { $0.section.tab == model.tab }
        ForEach(rest, id: \.section.id) { SectionView(model: $0, isLast: $0 === rest.last) }
    }

    @ToolbarContentBuilder private var defaultToolbar: some ToolbarContent {
        if info != nil { ToolbarItem(placement: .topBarTrailing) { more } }
        if #available(iOS 26, *) { ToolbarSpacer(.fixed, placement: .topBarTrailing) }
        if info != nil {
            ToolbarItem(placement: .topBarTrailing) {
                SourcesButton(model: model.sources)
            }
        }
    }
    /// The same as in the library.
    @ToolbarContentBuilder private func selectionToolbar(_ selection: ChapterSelection) -> some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) { Button(selection.isAll ? T.series.selectNone : T.series.selectAll) { selection.toggleAll() } }
        ToolbarItem(placement: .principal) { Text(T.counts.selectedChapters(selection.ids.count)).font(.headline).monospacedDigit() }
        ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { withAnimation(.snappy) { model.chapters?.selection = nil } } }
    }

    private var isTracked: Bool { app.library?.entry(model.key) != nil }
    private func isActionSection(_ section: SectionModel) -> Bool { if case .buttons? = section.content { true } else { false } }
    private var more: some View {
        Menu {
            if isTracked { Button(T.series.categories, systemImage: "folder") { isCategorizing = true } }
            Button(model.options.note.isEmpty ? T.series.addANote : T.series.editNote, systemImage: "note.text") { isEditingNote = true }
            Button(T.series.ownTitle, systemImage: "character.cursor.ibeam") { isEditingTitle = true }
            if !model.linkedTrackers.isEmpty { Button(tracker.isBuiltIn ? T.series.linkToATracker : T.series.otherTrackers, systemImage: "arrow.triangle.2.circlepath") { showsOthers = true } }
            if let chapters = model.chapters, !chapters.links.isEmpty { DownloadMenu(model: chapters, autoDownload: option(\.autoDownload)) }
            if let statistics = cachedStatistics.value(for: "\(app.historyRevision) \(model.key)", { app.core.logErrors { try $0.seriesReadingStatistics(tracker: tracker.id, series: model.key, clock: Dates.clock) } }) {
                Button(T.statistics.yourReading, systemImage: "chart.bar") { reading = statistics }
            }
            // parity: series.reread
            if app.library?.entry(model.key)?.previousTracking != nil { Button(T.library.stopRereading, systemImage: "arrow.uturn.backward") { model.cancelReread() } }
            // parity: series.private, series.quiet
            SwiftUI.Section {
                Toggle(T.series.readPrivately, systemImage: "eye.slash", isOn: option(\.isPrivate))
                if isTracked, settings.notifiesNewChapters {
                    Picker(T.series.notifications, systemImage: "bell", selection: notifiesAfter) {
                        ForEach(seriesNotificationChoices(), id: \.label) { Text($0.label).tag($0.afterCount) }
                    }
                    .pickerStyle(.menu)
                }
            }
            ForEach(Array(model.buttons.enumerated()), id: \.offset) { _, button in
                Button(button.title, systemImage: symbol(button.icon) ?? "arrow.up.right") { perform(button.action) }
            }
            SwiftUI.Section {
                Button(T.pageEditor.editPage, systemImage: "slider.horizontal.3") { isEditing = true }
                if !isTracked, let item = model.item { HideButton(item: item) { dismiss() } }
            }
        } label: { Label(T.common.more, systemImage: "ellipsis") }
    }

    /// Nil is never.
    private var notifiesAfter: Binding<UInt32?> {
        Binding(get: { model.options.isMuted ? nil : model.options.notifyAfterCount }, set: {
            var new = model.options
            new.isMuted = $0 == nil
            new.notifyAfterCount = $0 ?? 0
            model.updateOptions(new)
        })
    }
    private func option<Value>(_ path: WritableKeyPath<SeriesOptions, Value>) -> Binding<Value> {
        Binding(get: { model.options[keyPath: path] }, set: { value in
            var new = model.options
            new[keyPath: path] = value
            model.updateOptions(new)
        })
    }

    /// The cover again, large and blurred, behind the header.
    private var headerBackground: some View {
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
        let tab = Bindable(model).tab.animation(.snappy)
        return Group {
            if palette.style.tabs == .slider, !palette.style.isTinted {
                Picker("", selection: tab) {
                    ForEach(choices, id: \.id) { Text($0.title).tag($0.id) }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, Sizes.margin)
            } else {
                ScrollViewReader { bar in
                    Sideways(margin: palette.style.tabs == .folder ? 0 : Sizes.margin) { ChoiceBar(choices: choices, look: palette.style.tabs, isLarge: true, selected: tab) }
                        .background(palette.style.tabs == .folder ? palette.card : .clear)
                        .onChange(of: model.tab, initial: true) { withAnimation(.snappy) { bar.scrollTo(model.tab, anchor: .center) } }
                }
            }
        }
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
