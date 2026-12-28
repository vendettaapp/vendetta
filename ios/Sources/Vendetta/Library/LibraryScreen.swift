import SwiftUI
import VendettaCore

// parity: library.shelves, library.sort, library.filters, library.search, library.menu, search.other-titles, library.groups, library.own-shelves, library.search-everywhere
struct LibraryScreen: View {
    let tracker: Tracker
    @Environment(AppSettings.self) private var settings
    @State private var shelf = LibraryShelf.all
    /// Whether it opened with the shelf from the settings.
    @State private var hasStarted = false
    @State private var query = ""
    @State private var isFiltering = false
    /// What the core made of the library for this shelf. It stays until there is another one.
    @State private var view: LibraryView?
    @State private var failure: CoreError?
    /// Another one when the screen appears, because series may have a source now.
    @State private var visit: UInt32 = 0
    /// Set while several series are being picked.
    @State private var selected: Set<String>?
    @State private var showsStatistics = false
    @State private var isTidying = false
    @State private var showsProblems = false
    @State private var showsRemovedSeries = false
    @State private var isArranging = false
    @State private var isComparing = false
    @State private var showsPendingChanges = false
    @State private var isSuggesting = false
    @State private var editsShelves = false
    /// The saved filters that get another name.
    @State private var renamed: String?
    @State private var name = ""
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
        let library, settings, downloads, readings: Int
        let visit: UInt32
        let shelf: LibraryShelf
        let query: String
        let filters: [String: FilterValue]
    }

    var body: some View {
        Group {
            if app.library?.isLoaded == false {
                // Only for a moment. Whether it is empty isn't known yet.
                palette.background.ignoresSafeArea()
            } else if let library = app.library, tracker.account != nil || !library.entries.isEmpty || library.loadError != nil {
                list(library)
            } else {
                ContentUnavailableView {
                    Label(T.library.yoursOn(tracker: tracker.site), systemImage: "books.vertical")
                } description: {
                    Text(T.library.signInToSeeWhat)
                } actions: {
                    SignInButton(tracker: tracker) { Text(T.library.signIn).foregroundStyle(palette.onPrimary) }.buttonStyle(.borderedProminent).tint(palette.primary).buttonBorderShape(.capsule).controlSize(.large)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(palette.background.ignoresSafeArea())
            }
        }
        .tabTitle(T.library.library, tracker: tracker, isShown: selected == nil)
        .toolbar {
            if selected == nil {
                ToolbarItem(placement: .topBarTrailing) { Button(T.library.newChapters, systemImage: "calendar") { perform.open(.releases) } }
                ToolbarItem(placement: .topBarTrailing) { Button(T.library.history, systemImage: "clock") { perform.open(.history) } }
            }
        }
    }

    private func list(_ library: LibraryModel) -> some View {
        let key = ViewKey(library: library.revision, settings: settings.revision, downloads: filters.isEmpty ? 0 : app.downloads.revision, readings: app.historyRevision, visit: visit, shelf: shelf, query: query, filters: filters)
        // There is nothing to search, filter or sort yet.
        let isEmpty = library.entries.isEmpty
        // An empty library would say that everything is gone.
        let problem = (isEmpty ? library.loadError : nil) ?? (view == nil ? failure : nil)
        let shown = (view?.seriesIds ?? []).compactMap { library.entries[$0] }
        return RefreshingScroll {
            await library.refresh(force: true)
            visit = await library.startVisit()
        } content: {
            if !isEmpty { SearchField(hint: T.library.searchYourLibrary, text: $query).padding(.top, 8).padding(.bottom, 6) }
            LazyVStack(alignment: .leading, spacing: 0) {
                if !isEmpty { shelves(view?.shelves ?? []).padding(.bottom, 12) }
                if tracker.account == nil {
                    HStack {
                        Text(T.library.youreSignedOutChangesStay).font(.footnote).foregroundStyle(palette.muted)
                        Spacer()
                        SignInButton(tracker: tracker) { Text(T.library.signIn) }.font(.footnote.bold())
                    }
                    .padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                } else if library.pendingChangeCount > 0 {
                    Button { showsPendingChanges = true } label: {
                        VStack(alignment: .leading, spacing: 8) {
                            if let progress = library.sendProgress { SendProgressBar(progress: progress) }
                            HStack(spacing: 6) {
                                Label(T.library.changesWaiting(library.pendingChangeCount), systemImage: "arrow.triangle.2.circlepath").monospacedDigit()
                                Image(systemName: "chevron.right").imageScale(.small).accessibilityHidden(true)
                            }
                        }
                        .contentShape(.rect)
                    }
                        .buttonStyle(.plain)
                        .font(.footnote).foregroundStyle(palette.muted)
                        .padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                        .task { await library.watchPendingChanges() }
                }
                if !library.refreshProblems.isEmpty, selected == nil {
                    Button { showsProblems = true } label: {
                        HStack(spacing: 6) {
                            Label(T.library.notRefreshed(library.refreshProblems.reduce(0) { $0 + $1.series.count }), systemImage: "exclamationmark.circle")
                            Image(systemName: "chevron.right").imageScale(.small).accessibilityHidden(true)
                        }
                        .font(.footnote).foregroundStyle(palette.muted).contentShape(.rect)
                    }
                    .buttonStyle(.plain).padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                }
                // parity: library.gone
                if !library.removedSeries.isEmpty, selected == nil {
                    Button { showsRemovedSeries = true } label: {
                        HStack(spacing: 6) {
                            Label(T.library.gone(library.removedSeries.count), systemImage: "questionmark.circle")
                            Image(systemName: "chevron.right").font(.caption2.weight(.semibold))
                        }
                        .font(.footnote).foregroundStyle(palette.muted).contentShape(.rect)
                    }
                    .buttonStyle(.plain).padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                }
                if let going = view?.continueReading, !going.isEmpty, selected == nil {
                    ContinueRow(items: going).padding(.top, 8).padding(.bottom, 24)
                    if view?.groups.isEmpty == true { ListHeading(title: T.reader.allSeries).padding(.bottom, settings.showsLibraryCovers ? 10 : 2) }
                }
                Group {
                    if let groups = view?.groups, !groups.isEmpty {
                        ForEach(groups, id: \.title) { group in
                            ListHeading(title: group.title, count: group.seriesIds.count, isCollapsed: group.isCollapsed) { settings.options.collapsedGroups.toggle(group.title) }
                                .padding(.top, group.title == groups.first?.title ? 4 : 24).padding(.bottom, settings.showsLibraryCovers && !group.isCollapsed ? 10 : 2)
                            if !group.isCollapsed { series(group.seriesIds.compactMap { library.entries[$0] }, view) }
                        }
                    } else {
                        series(shown, view)
                    }
                }
                .environment(\.selectSeries) { id in withAnimation(.snappy) { selected = [id] } }
                .environment(\.perform, selected == nil ? perform : ActionHandler(open: { if case .series(let id, _, _) = $0 { toggle(id) } }))
                if let problem {
                    ErrorView(error: problem) { library.reload() }.padding(.top, 60)
                } else if shown.isEmpty, view != nil {
                    if library.isSyncing, isEmpty {
                        PlaceholderView(shape: .placeholderShape(.compact))
                    } else {
                        let isFiltered = !isEmpty && (!query.isEmpty || !filters.isEmpty)
                        ContentUnavailableView {
                            Label(isFiltered ? T.library.noMatches : T.library.nothingHereYet, systemImage: "tray")
                        } description: {
                            Text(isFiltered ? T.library.tryAnotherTitleOrFilter : T.library.seriesYouTrackAppearHere)
                        } actions: {
                            if isEmpty {
                                PillButton(title: T.search.search, systemImage: "magnifyingglass") { (app.requestedTab, app.requestedQuery) = (.search, "") }
                            } else if !filters.isEmpty, query.isEmpty {
                                PillButton(title: T.search.removeFilters) { filterBinding.wrappedValue = [:] }
                            }
                        }
                        .padding(.top, 60)
                    }
                }
                if !query.isEmpty, !isEmpty, selected == nil {
                    if let more = view?.otherMatchCount, more > 0 {
                        PillButton(title: T.library.moreElsewhere(more), systemImage: "books.vertical") {
                            shelf = .all
                            settings.options.libraryFilters[tracker.id] = nil
                        }
                        .frame(maxWidth: .infinity).padding(.top, 20)
                    }
                    PillButton(title: T.library.searchAll(tracker: tracker.site), systemImage: "magnifyingglass") { perform.open(.search(query: query, filters: [:])) }
                        .frame(maxWidth: .infinity).padding(.top, view?.otherMatchCount == 0 ? 20 : 10)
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
                    let ids = Set(view?.visibleIds ?? [])
                    let hasAll = ids.isSubset(of: selected)
                    Button(hasAll ? T.library.selectNone : T.library.selectAll) { self.selected = hasAll ? [] : ids }
                }
                ToolbarItem(placement: .principal) { Text(T.counts.selectedSeries(selected.count)).font(.headline).monospacedDigit() }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { withAnimation(.snappy) { self.selected = nil } } }
            } else if !isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(T.library.filter, systemImage: filters.isEmpty ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill") { isFiltering = true }
                }
                ToolbarItem(placement: .topBarTrailing) { options(shown, view) }
            }
        }
        .onAppear { visit = library.startVisit() }
        .task(id: key) {
            if !hasStarted {
                hasStarted = true
                let start = app.core.logErrors { try $0.libraryStart(tracker: tracker.id) } ?? .all
                guard start == shelf else { return shelf = start }
            }
            do {
                let new = try await app.core.runInBackground { [tracker, edits = library.userEditCount] in
                    try $0.libraryView(tracker: tracker.id, shelf: key.shelf, text: key.query, filter: key.filters, visit: key.visit, edits: edits)
                }
                // Something else was asked for since.
                guard !Task.isCancelled else { return }
                // A group folds here, not at the tap, because the core decides what it shows.
                withAnimation(isFolding(new) ? .snappy : nil) { (view, failure) = (new, nil) }
            } catch {
                error.core.log()
                failure = error.core
            }
        }
        // The user is asked again on coming back.
        .onChange(of: phase) { if phase == .background, view?.shelves.first(where: { $0.shelf == shelf })?.isLocked == true { shelf = .all } }
        // Categories can disappear while one is open.
        .onChange(of: view?.shelves.map(\.shelf)) { _, shelves in if let shelves, !shelves.contains(shelf) { shelf = .all } }
        .sheet(isPresented: $showsRemovedSeries) { RemovedSeriesSheet(tracker: tracker, library: library) }
        .sheet(isPresented: $isArranging, onDismiss: { visit = library.startVisit() }) {
            let pinned = Set(view?.pinnedIds ?? [])
            ReorderSheet(library: library, isReversed: view?.order.isReversed == true, series: shown.map(\.item).filter { !pinned.contains($0.id) })
        }
        .sheet(isPresented: $showsStatistics) { if let view { LibraryStatisticsSheet(numbers: view.statistics) {
            shelf = $0.shelf
            settings.options.libraryFilters[tracker.id] = $0.filters.isEmpty ? nil : $0.filters
        } } }
        .sheet(isPresented: $isTidying) {
            TidyingScreen(tracker: tracker, library: library) { perform.series($0, from: "library/\($0.id)") }.environment(\.palette, palette)
        }
        .sheet(isPresented: $showsProblems) {
            RefreshProblemsScreen(library: library) { perform.series($0, from: "library/\($0.id)") }.environment(\.palette, palette)
        }
        .sheet(isPresented: $showsPendingChanges) { PendingChangesScreen(tracker: tracker, library: library).environment(\.palette, palette) }
        .sheet(isPresented: $editsShelves) {
            NavigationStack {
                CategoriesScreen(library: library).toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { editsShelves = false } } }
            }
            .environment(\.palette, palette).tint(palette.link)
        }
        .namePrompt(T.library.renameThisShelf, isPresented: Binding(get: { renamed != nil }, set: { if !$0 { renamed = nil } }), name: $name) { [renamed] new in
            guard let renamed else { return }
            app.core.showErrors { try $0.renameLibraryFilter(tracker: tracker.id, name: renamed, to: new) }
            settings.reload()
            if shelf == .savedFilter(name: renamed) { shelf = .savedFilter(name: new) }
        }
        .sheet(isPresented: $isComparing) { CompareTrackersScreen(tracker: tracker).environment(\.palette, palette) }
        .sheet(isPresented: $isSuggesting) {
            SuggestionSheet(tracker: tracker.id, shown: shown.map(\.item.id)) { perform.series($0, from: "library/\($0.id)") }.environment(\.palette, palette)
        }
        .sheet(isPresented: $isFiltering) {
            FilterSheet(available: view?.filters ?? [], filters: filterBinding, saveFilter: saveFilter, count: count).environment(\.palette, palette).tint(palette.link)
        }
    }

    /// Whether the same groups are there, but others are folded.
    private func isFolding(_ new: LibraryView) -> Bool {
        guard let old = view?.groups, old.map(\.title) == new.groups.map(\.title) else { return false }
        return old.map(\.isCollapsed) != new.groups.map(\.isCollapsed)
    }

    @ViewBuilder private func series(_ entries: [LibraryEntry], _ view: LibraryView?) -> some View {
        let pinned = Set(view?.pinnedIds ?? [])
        if settings.showsLibraryCovers {
            SeriesGrid { ForEach(entries, id: \.item.id) { entry in LibraryCell(entry: entry, isPinned: pinned.contains(entry.item.id), isSelected: isSelected(entry)) } }
        } else {
            RowList(entries, id: \.item.id) { _, line, entry in
                LibraryRow(entry: entry, isPinned: pinned.contains(entry.item.id), isSelected: isSelected(entry)).striped(line, palette)
                if !palette.style.isStriped { Divider().overlay(palette.border).padding(.leading, Sizes.text()) }
            }
        }
    }

    private func saveFilter(_ filters: [String: FilterValue], as name: String) {
        guard app.core.showErrors({ try $0.saveLibraryFilter(tracker: tracker.id, name: name, filters: filters) }) != nil else { return }
        settings.reload()
        shelf = .savedFilter(name: name)
    }

    private func count(_ filters: [String: FilterValue]) async -> Int? {
        let found = try? await app.core.runInBackground { [tracker, shelf, query] core in core.logErrors { try $0.libraryCount(tracker: tracker.id, shelf: shelf, text: query, filter: filters) } }
        return found.map(Int.init)
    }

    private func isSelected(_ entry: LibraryEntry) -> Bool? { selected.map { $0.contains(entry.item.id) } }
    private func toggle(_ id: String) {
        guard var now = selected else { return }
        if now.remove(id) == nil { now.insert(id) }
        selected = now
    }

    /// How the library looks, which is rarely changed.
    private func options(_ shown: [LibraryEntry], _ view: LibraryView?) -> some View {
        @Bindable var settings = settings
        return Menu {
            Button(T.library.select, systemImage: "checkmark.circle") { withAnimation(.snappy) { selected = [] } }.disabled(shown.isEmpty)
            Button(T.library.suggestSomething, systemImage: "shuffle") { isSuggesting = true }.disabled(shown.isEmpty)
            Menu(T.library.sortBy, systemImage: "arrow.up.arrow.down") {
                if let order = view?.order { sortButton(order) }
            }
            Picker(T.library.groupBy, systemImage: "square.grid.3x1.below.line.grid.1x2", selection: $settings.options.libraryGrouping) {
                ForEach(LibraryGrouping.allCases, id: \.self) { Text(Texts.observed($0.label())) }
            }
            .pickerStyle(.menu)
            LayoutPicker(showsCovers: $settings.options.showsLibraryCovers)
            Button(T.library.statistics, systemImage: "chart.bar") { showsStatistics = true }
            Button(T.tidying.title, systemImage: "wand.and.stars") { isTidying = true }
            if !app.linkedTrackers(of: tracker).isEmpty { Button(T.trackers.compare, systemImage: "arrow.left.arrow.right") { isComparing = true } }
        } label: { Label(T.common.options, systemImage: "ellipsis") }
    }

    // parity: library.shelf-order, library.own-order
    @ViewBuilder private func sortButton(_ order: ShelfOrder) -> some View {
        let set = { (change: (inout ShelfOrder) -> Void) in
            var new = order
            change(&new)
            // Switching to manual order writes a position for every series, which takes a while in a large library.
            Task { [new] in
                do {
                    try await app.core.runInBackground { [id = tracker.id, shelf] in try $0.setLibraryOrder(tracker: id, shelf: shelf, order: new) }
                    settings.reload()
                } catch { error.core.tell() }
            }
        }
        Picker(T.library.sortBy2, selection: Binding(get: { order.sort }, set: { sort in set { $0.sort = sort } })) {
            ForEach(librarySorts(), id: \.self) { Text(Texts.observed($0.label())) }
        }
        .pickerStyle(.inline)
        if order.sort == .manual { Button(T.library.arrange, systemImage: "line.3.horizontal") { isArranging = true } }
        Toggle(T.library.reverseOrder, isOn: Binding(get: { order.isReversed }, set: { on in set { $0.isReversed = on } }))
        if shelf != .all { Toggle(T.library.onlyThisShelf, isOn: Binding(get: { order.isCustom }, set: { on in set { $0.isCustom = on } })) }
        // parity: library.first
        if order.sort != .manual {
            Picker(T.library.alwaysFirst, selection: Binding(get: { settings.options.libraryPriority }, set: { settings.options.libraryPriority = $0 })) {
                ForEach(LibraryPriority.allCases, id: \.self) { Text(Texts.observed($0.label())) }
            }
            .pickerStyle(.menu)
        }
    }

    private func shelves(_ all: [ShelfCount]) -> some View {
        ScrollViewReader { row in
            Sideways {
                HStack(spacing: 8) {
                    ForEach(all, id: \.shelf) { item in
                        chip(item)
                        // The user's own are apart from the tracker's.
                        if isUserCreated(item), item == all.last(where: isUserCreated) { Divider().frame(height: 20) }
                    }
                }
            }
            .scrollClipDisabled()
            .onChange(of: shelf) { withAnimation(.snappy) { row.scrollTo(shelf, anchor: .center) } }
            // A shelf that was just saved is chosen before it is here.
            .onChange(of: all.map(\.shelf)) { withAnimation(.snappy) { row.scrollTo(shelf, anchor: .center) } }
        }
        .selectionFeedback(shelf)
    }

    private func open(_ item: ShelfCount) {
        guard item.isLocked, shelf != item.shelf else { return shelf = item.shelf }
        Task { if await AppLock.shared.authenticate(T.lock.openCategory(name: item.title)) { shelf = item.shelf } }
    }

    private func isUserCreated(_ item: ShelfCount) -> Bool {
        switch item.shelf {
        case .category, .savedFilter: true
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
                .foregroundStyle(on ? palette.onSelected.opacity(0.8) : palette.muted)
            }
            .chip(on: on, palette: palette)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .contextMenu {
            // parity: library.shelf-choice
            Button(T.library.editShelves, systemImage: "slider.horizontal.3") { editsShelves = true }
            if case .savedFilter(let saved) = item.shelf {
                Button(T.library.renameThisShelf, systemImage: "pencil") { (renamed, name) = (saved, saved) }
                RemoveButton(T.library.deleteThisShelf) {
                    app.core.showErrors { try $0.removeLibraryFilter(tracker: tracker.id, name: saved) }
                    settings.reload()
                }
            }
        }
    }
}
