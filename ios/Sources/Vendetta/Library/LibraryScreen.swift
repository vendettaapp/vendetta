import SwiftUI
import VendettaCore

// parity: library.shelves, library.sort, library.filters, library.search, library.menu, search.other-titles, library.groups, library.own-shelves, library.random, library.search-everywhere
struct LibraryScreen: View {
    let tracker: Tracker
    @Environment(AppSettings.self) private var settings
    @State private var shelf: LibraryShelf
    @State private var query = ""
    @State private var isFiltering = false
    @State private var views = Remembered<ViewKey, LibraryView?>()
    /// Goes up when the screen appears, because series may have a source now.
    @State private var visits = 0
    /// Set while several series are being picked.
    @State private var selected: Set<String>?
    @State private var showsStatistics = false
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.scenePhase) private var phase

    /// By their id in the filter sheet. Kept until they are changed.
    private var filters: [String: FilterValue] { settings.libraryFilters[tracker.id] ?? [:] }
    private var filterBinding: Binding<[String: FilterValue]> {
        Binding(get: { filters }, set: { settings.options.libraryFilters[tracker.id] = $0.isEmpty ? nil : $0 })
    }

    /// What the core's answer depends on.
    private struct ViewKey: Equatable {
        let library, settings, visits, downloads: Int
        let shelf: LibraryShelf
        let query: String
        let filters: [String: FilterValue]
    }

    init(tracker: Tracker) {
        self.tracker = tracker
        let wanted = tracker.tracking?.statuses.first { $0 == AppSettings.shared.libraryStatus }
        _shelf = State(initialValue: wanted.map { .status(status: $0) } ?? .all)
    }

    var body: some View {
        Group {
            if let library = app.library, tracker.account != nil || !library.entries.isEmpty {
                list(library)
            } else {
                ContentUnavailableView {
                    Label(T.library.yoursOn(tracker: tracker.site), systemImage: "books.vertical")
                } description: {
                    Text(T.library.signInToSeeWhat)
                } actions: {
                    SignInButton(tracker: tracker) { Text(T.library.signIn) }.buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(palette.background.ignoresSafeArea())
            }
        }
        .tabTitle(T.library.library, tracker: tracker, isShown: selected == nil)
        .toolbar {
            if selected == nil {
                ToolbarItem(placement: .topBarTrailing) { Button(T.library.history, systemImage: "clock") { perform.open(.history) } }
            }
        }
    }

    private func list(_ library: LibraryModel) -> some View {
        let key = ViewKey(library: library.changes, settings: settings.changes, visits: visits, downloads: filters.isEmpty ? 0 : app.downloads.changes, shelf: shelf, query: query, filters: filters)
        let view = views.value(for: key) { try? app.core.libraryView(tracker: tracker.id, shelf: shelf, text: query, filter: filters) }
        let shown = (view?.shown ?? []).compactMap { library.entries[$0] }
        return RefreshingScroll { await library.refresh(force: true) } content: {
            SearchField(hint: T.library.searchYourLibrary, text: $query).padding(.top, 8).padding(.bottom, 6)
            LazyVStack(alignment: .leading, spacing: 0) {
                shelves(view?.shelves ?? []).padding(.bottom, 12)
                if tracker.account == nil {
                    HStack {
                        Text(T.library.youreSignedOutChangesStay).font(.footnote).foregroundStyle(palette.muted)
                        Spacer()
                        SignInButton(tracker: tracker) { Text(T.library.signIn) }.font(.footnote.bold())
                    }
                    .padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                } else if library.waiting > 0 {
                    Label(T.library.changesWaiting(library.waiting), systemImage: "arrow.triangle.2.circlepath")
                        .font(.footnote).foregroundStyle(palette.muted)
                        .padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                }
                Group {
                    if let groups = view?.groups, !groups.isEmpty {
                        ForEach(groups, id: \.title) { group in
                            ListHeading(title: group.title, count: group.series.count)
                                .padding(.top, group.title == groups.first?.title ? 4 : 24).padding(.bottom, settings.libraryCovers ? 10 : 2)
                            series(group.series.compactMap { library.entries[$0] }, library)
                        }
                    } else {
                        series(shown, library)
                    }
                }
                .environment(\.selectSeries) { id in withAnimation(.snappy) { selected = [id] } }
                .environment(\.perform, selected == nil ? perform : Performer(open: { if case .series(let id, _, _) = $0 { toggle(id) } }))
                if shown.isEmpty {
                    if library.isSyncing, library.entries.isEmpty {
                        PlaceholderView(shape: .shape(.compact))
                    } else {
                        let isFiltered = !query.isEmpty || !filters.isEmpty
                        ContentUnavailableView(isFiltered ? T.library.noMatches : T.library.nothingHereYet, systemImage: "tray",
                                               description: Text(isFiltered ? T.library.tryAnotherTitleOrFilter : T.library.seriesYouTrackAppearHere))
                            .padding(.top, 60)
                    }
                }
                if !query.isEmpty, selected == nil {
                    Button { perform.open(.search(query: query, filters: [:])) } label: {
                        Label(T.library.searchAll(tracker: tracker.site), systemImage: "magnifyingglass").font(.subheadline.weight(.semibold))
                            .padding(.horizontal, 18).frame(minHeight: 40).pill(prominent: false, palette: palette)
                    }
                    .buttonStyle(.plain).foregroundStyle(palette.text)
                    .frame(maxWidth: .infinity).padding(.top, 20)
                }
            }
            .padding(.vertical, 8)
        }
        .themedBackground(palette)
        .scrollDismissesKeyboard(.immediately)
        .safeAreaInset(edge: .bottom) {
            if let selected, let options = tracker.tracking {
                SelectionBar(tracker: tracker, library: library, options: options, selected: selected) { withAnimation(.snappy) { self.selected = nil } }
            }
        }
        .toolbar(selected == nil ? .automatic : .hidden, for: .tabBar)
        .toolbar {
            if let selected {
                ToolbarItem(placement: .topBarLeading) {
                    let ids = Set(shown.map(\.item.id))
                    Button(ids.isSubset(of: selected) ? T.library.selectNone : T.library.selectAll) { self.selected = ids.isSubset(of: selected) ? [] : ids }
                }
                ToolbarItem(placement: .principal) { Text(T.counts.selectedSeries(selected.count)).font(.headline).monospacedDigit() }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { withAnimation(.snappy) { self.selected = nil } } }
            } else {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(T.library.filter, systemImage: filters.isEmpty ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill") { isFiltering = true }
                }
                ToolbarItem(placement: .topBarTrailing) { options(shown) }
            }
        }
        .onAppear { visits += 1 }
        // Whoever comes back is asked again.
        .onChange(of: phase) { if phase == .background, view?.shelves.first(where: { $0.shelf == shelf })?.isLocked == true { shelf = .all } }
        // Categories can disappear while one is open.
        .onChange(of: view?.shelves.map(\.shelf)) { _, shelves in if let shelves, !shelves.contains(shelf) { shelf = .all } }
        .sheet(isPresented: $showsStatistics) { if let view { StatisticsScreen(numbers: view.statistics) } }
        .sheet(isPresented: $isFiltering) {
            FilterSheet(available: view?.filters ?? [], filters: filterBinding, keep: keep).environment(\.palette, palette).tint(palette.link)
        }
    }

    @ViewBuilder private func series(_ entries: [LibraryEntry], _ library: LibraryModel) -> some View {
        if settings.libraryCovers {
            SeriesGrid { ForEach(entries, id: \.item.id) { entry in LibraryCell(entry: entry, isSelected: isSelected(entry)) } }
        } else {
            ForEach(Array(entries.enumerated()), id: \.element.item.id) { index, entry in
                LibraryRow(entry: entry, isSelected: isSelected(entry)).striped(index, palette)
                if !palette.style.isStriped { Divider().overlay(palette.border).padding(.leading, Sizes.text()) }
            }
        }
    }

    private func keep(_ filters: [String: FilterValue], as name: String) {
        guard app.core.attempt({ try $0.keepLibraryView(tracker: tracker.id, name: name, filters: filters) }) != nil else { return }
        settings.reload()
        shelf = .filtered(name: name)
    }

    private func isSelected(_ entry: LibraryEntry) -> Bool? { selected.map { $0.contains(entry.item.id) } }
    private func toggle(_ id: String) {
        guard var now = selected else { return }
        if now.remove(id) == nil { now.insert(id) }
        selected = now
    }

    /// How the library looks, which is rarely changed.
    private func options(_ shown: [LibraryEntry]) -> some View {
        @Bindable var settings = settings
        return Menu {
            Button(T.library.select, systemImage: "checkmark.circle") { withAnimation(.snappy) { selected = [] } }.disabled(shown.isEmpty)
            Button(T.library.openAtRandom, systemImage: "shuffle") { if let one = shown.randomElement() { perform.series(one.item, from: "library/\(one.item.id)") } }.disabled(shown.isEmpty)
            Menu(T.library.sortBy, systemImage: "arrow.up.arrow.down") {
                Picker(T.library.sortBy2, selection: $settings.options.librarySort) { ForEach(librarySorts(), id: \.self) { Text(Texts.said($0.label())) } }.pickerStyle(.inline)
                Toggle(T.library.reverseOrder, isOn: $settings.options.libraryReversed)
            }
            Picker(T.library.groupBy, systemImage: "square.grid.3x1.below.line.grid.1x2", selection: $settings.options.libraryGrouping) {
                ForEach(LibraryGrouping.allCases, id: \.self) { Text(Texts.said($0.label())) }
            }
            .pickerStyle(.menu)
            LayoutPicker(showsCovers: $settings.options.libraryCovers)
            Button(T.library.statistics, systemImage: "chart.bar") { showsStatistics = true }
        } label: { Label(T.common.options, systemImage: "ellipsis") }
    }

    private func shelves(_ all: [ShelfCount]) -> some View {
        Sideways {
            HStack(spacing: 8) {
                ForEach(all, id: \.shelf) { item in
                    chip(item)
                    // The user's own are apart from the tracker's.
                    if isOwn(item), item == all.last(where: isOwn) { Divider().frame(height: 20) }
                }
            }
        }
        .scrollClipDisabled()
        .selectionFeedback(shelf)
    }

    private func open(_ item: ShelfCount) {
        guard item.isLocked, shelf != item.shelf else { return shelf = item.shelf }
        Task { if await AppLock.shared.ask(T.lock.openCategory(name: item.title)) { shelf = item.shelf } }
    }

    private func isOwn(_ item: ShelfCount) -> Bool {
        switch item.shelf {
        case .category, .filtered: true
        case .all, .status: false
        }
    }

    private func chip(_ item: ShelfCount) -> some View {
        let on = shelf == item.shelf
        return Button { open(item) } label: {
            HStack(spacing: 5) {
                Text(item.title)
                Group {
                    // parity: library.hidden-categories
                    if item.isLocked, !on { Image(systemName: "lock.fill").imageScale(.small) } else { Text("\(item.count)").monospacedDigit() }
                }
                .foregroundStyle(on ? palette.onPrimary.opacity(0.8) : palette.muted)
            }
            .chip(on: on, palette: palette)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .contextMenu {
            if case .filtered(let name) = item.shelf {
                Button(T.library.deleteThisShelf, systemImage: "trash", role: .destructive) { settings.options.libraryViews[tracker.id]?.removeAll { $0.name == name } }
            }
        }
    }
}
