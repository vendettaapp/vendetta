import SwiftUI
import VendettaCore

/// What was read, and what was marked to come back to.
struct HistoryScreen: View {
    let tracker: Tracker
    /// It has a tab of its own.
    var isRoot = false
    private enum HistoryTab { case read, bookmarks, pages, viewed }
    @State private var tab = HistoryTab.read
    @Environment(\.palette) private var palette

    var body: some View {
        Group {
            switch tab {
            case .read: ReadingList(tracker: tracker)
            case .bookmarks: BookmarkList(tracker: tracker)
            case .pages: FavoritePagesList(tracker: tracker)
            case .viewed: ViewedList(tracker: tracker)
            }
        }
        // Four of them don't fit into the bar.
        .topBar {
            Picker("", selection: $tab) {
                Text(T.history.history).tag(HistoryTab.read)
                Text(T.history.bookmarks).tag(HistoryTab.bookmarks)
                Text(T.reader.pages).tag(HistoryTab.pages)
                Text(T.history.viewed).tag(HistoryTab.viewed)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, Sizes.margin).padding(.vertical, 8)
        }
        .themedBackground(palette)
        .navigationTitle(T.history.history)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(BarColor())
        .toolbar {
            if isRoot { TrackerToolbarItem(tracker: tracker) }
        }
    }
}

private struct PageRows<Rows: View>: View {
    @ViewBuilder let rows: Rows
    @Environment(\.palette) private var palette
    var body: some View { List { rows }.recoloringSeparators(palette).pageList() }
}

// parity: history.bookmarks
private struct BookmarkList: View {
    let tracker: Tracker
    @State private var bookmarks: [Bookmark]?
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        PageRows {
            ForEach(Array((bookmarks ?? []).enumerated()), id: \.element) { index, bookmark in
                HistoryRow(item: bookmark.item, text: bookmark.name, time: Text(Date(timeIntervalSince1970: TimeInterval(bookmark.addedAt)), format: .dateTime.day().month()))
                    .swipeActions { Button(T.common.remove, role: .destructive) { remove(bookmark) }.tint(.red) }
                    .seriesMenu(bookmark.item) {
                        SeriesMenu(item: bookmark.item)
                        Divider()
                        RemoveButton(T.history.removeBookmark, symbol: "bookmark.slash") { remove(bookmark) }
                    }
                    .pageRow(index, palette)
            }
        }
        .overlay {
            if bookmarks?.isEmpty == true {
                ContentUnavailableView(T.history.noBookmarks, systemImage: "bookmark", description: Text(T.history.holdAChapterInA))
            }
        }
        .task(id: app.historyRevision) {
            let now = try? await app.core.runInBackground { [id = tracker.id] core in core.logErrors { try $0.bookmarks(tracker: id, series: nil) } }
            if let now, !Task.isCancelled { bookmarks = now }
        }
    }

    private func remove(_ bookmark: Bookmark) {
        app.offerUndo(app.core.showErrors { try $0.removeBookmark(tracker: tracker.id, series: bookmark.item.id, chapter: bookmark.chapter) })
        app.historyChanged()
    }
}

/// Series that were only looked at.
// parity: history.viewed
private struct ViewedList: View {
    let tracker: Tracker
    @State private var viewed: [ViewedSeries] = []
    @State private var isClearing = false
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        PageRows {
            ForEach(Array(viewed.enumerated()), id: \.element.item.id) { index, one in
                HistoryRow(item: one.item, text: nil, time: Text(Date(timeIntervalSince1970: TimeInterval(one.viewedAt)), format: .dateTime.day().month()))
                    .swipeActions { Button(T.common.remove, role: .destructive) { remove(one.item.id) }.tint(.red) }
                    .seriesMenu(one.item) {
                        SeriesMenu(item: one.item)
                        Divider()
                        RemoveButton(T.history.forget) { remove(one.item.id) }
                    }
                    .pageRow(index, palette)
            }
        }
        .overlay {
            if viewed.isEmpty { ContentUnavailableView(T.history.nothingViewed, systemImage: "eye", description: Text(T.history.viewedText)) }
        }
        .toolbar {
            if !viewed.isEmpty { ToolbarItem(placement: .topBarTrailing) {
                Menu { RemoveButton(T.common.clear) { isClearing = true } } label: { Label(T.common.options, systemImage: "ellipsis") }
            } }
        }
        .alert(T.history.clearViewed, isPresented: $isClearing) {
            Button(T.common.clear, role: .destructive) { remove(nil) }
            Button(T.common.cancel, role: .cancel) {}
        }
        // One that was added is in the library now.
        .task(id: app.library?.revision) { await reload() }
    }

    private func reload() async {
        let id = tracker.id
        let found = try? await app.core.runInBackground { try $0.viewedSeries(tracker: id) }
        if let found, !Task.isCancelled { viewed = found }
    }
    private func remove(_ series: String?) {
        app.core.showErrors { try $0.removeViewedSeries(tracker: tracker.id, series: series) }
        Task { await reload() }
    }
}

/// A chapter with its series, which it opens.
struct HistoryRow: View {
    let item: SeriesItem
    let text: String?
    var time: Text?
    /// Whether it can go on from here.
    var continues = false
    var isMuted = false
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app

    var body: some View {
        HStack(spacing: Sizes.gap) {
            button
            // parity: history.continue
            if continues, app.isLinked(item.id) {
                ContinueButton(item: item).labelStyle(.iconOnly).buttonStyle(.borderless).font(.body.weight(.semibold)).frame(minWidth: 32, minHeight: 44)
            }
        }
    }

    private var line: Text? {
        guard let text, let time else { return text.map { Text($0) } ?? time }
        return Text("\(text) · \(time)") // not translated
    }
    private var button: some View {
        Button { perform.series(item, from: "history \(item.id)") } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(isMuted ? palette.muted : palette.text).lines(2)
                    // At the end of the row, buttons that only some rows have would push the time to another place in each.
                    if let line { line.font(.footnote).foregroundStyle(palette.muted) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

/// What was read on this device, by day.
// parity: history.days, history.remove, history.by-series, history.clear-period, history.filter
private struct ReadingList: View {
    let tracker: Tracker
    @State private var query = ""
    @State private var entries: [HistoryEntry] = []
    @State private var days: [HistoryDay] = []
    /// Lines that show each of their chapters.
    @State private var expandedGroups: Set<String> = []
    @State private var filter = HistoryFilter.all
    @State private var isComplete = false
    @State private var totals: ReadingTotals?
    /// Goes up with every other list. Until the first one is there, nothing says that nothing was ever read.
    @State private var listRevision = 0
    @State private var loadError: CoreError?
    /// How much of it is about to be cleared.
    @State private var periodToClear: HistoryPeriod?
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    nonisolated private static let page: UInt32 = 100
    /// Whether anything was ever read. Until then there is nothing to search, filter or clear.
    private var hasHistory: Bool { (totals?.seriesCount ?? 0) > 0 }

    var body: some View {
        @Bindable var settings = settings
        PageRows {
            if hasHistory || !query.isEmpty { SearchField(hint: T.search.search, text: $query).pagePart(top: 4, bottom: 6) }
            if let totals, hasHistory, query.isEmpty {
                NavigationLink { ReadingStatisticsScreen(tracker: tracker) } label: {
                    LabeledContent { Text(readingTime(totals.seconds)).foregroundStyle(palette.muted) } label: { Text(T.history.statistics).fontWeight(.semibold).foregroundStyle(palette.text) }.font(.subheadline)
                }
                .padding(palette.inset(14)).panel(palette).padding(.horizontal, Sizes.margin).pagePart(top: 8, bottom: 8)
            }
            if filter != .all {
                Button { filter = .all } label: {
                    HStack(spacing: 6) {
                        Text(Texts.observed(filter.label()))
                        Image(systemName: "xmark").font(.caption2.bold())
                    }
                    .chip(on: true, palette: palette)
                }
                .buttonStyle(.plain).accessibilityLabel(T.common.removeNamed(name: Texts.observed(filter.label())))
                .padding(.horizontal, Sizes.margin).pagePart(top: 8, bottom: 4)
            }
            ForEach(days, id: \.startsAt) { day in
                DayHeading(day: day.name ?? Dates.local(day.startsAt).text(date: .complete, time: .omitted)).pagePart(top: 14, bottom: 4)
                ForEach(Array(day.groups.enumerated()), id: \.element.latest.id) { index, line in
                    let key = "\(day.startsAt) \(line.latest.item.id)"
                    row(line, key).pageRow(index, palette)
                    if !line.earlier.isEmpty, expandedGroups.contains(key) {
                        ForEach([line.latest] + line.earlier, id: \.id) { entry in singleRow(entry).pageRow(index, palette) }
                    }
                }
            }
            if listRevision > 0, !isComplete {
                ProgressView().frame(maxWidth: .infinity).pagePart(top: 16, bottom: 16).id("\(listRevision) \(entries.count)").task { await loadMore() }
            }
        }
        .overlay {
            if listRevision == 0, let loadError {
                ErrorView(error: loadError) { await load() }
            } else if entries.isEmpty, isComplete, !query.isEmpty {
                ContentUnavailableView.search(text: query)
            } else if entries.isEmpty, isComplete, filter != .all {
                ContentUnavailableView(T.library.noMatches, systemImage: "clock")
            } else if entries.isEmpty, isComplete {
                ContentUnavailableView(T.history.nothingReadYet, systemImage: "clock", description: Text(T.history.chaptersYouReadHereAre))
            }
        }
        .toolbar {
            if hasHistory { ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Picker(T.history.show, systemImage: "line.3.horizontal.decrease", selection: $filter) {
                        ForEach(HistoryFilter.allCases, id: \.self) { Text(Texts.observed($0.label())) }
                    }
                    .pickerStyle(.menu)
                    Toggle(T.history.oneRowPerSeries, systemImage: "rectangle.stack", isOn: $settings.options.groupsHistory)
                    Menu(T.common.clear, systemImage: "trash") {
                        ForEach(HistoryPeriod.allCases, id: \.self) { period in Button(Texts.observed(period.label()), role: .destructive) { periodToClear = period } }
                    }
                } label: { Label(T.common.options, systemImage: "ellipsis") }
            } }
        }
        .alert(periodToClear == .all ? T.history.clearAllHistory : T.history.clearPeriod(period: periodToClear?.label() ?? ""), isPresented: Binding(get: { periodToClear != nil }, set: { if !$0 { periodToClear = nil } }), presenting: periodToClear) { period in
            Button(T.history.clearHistory, role: .destructive) {
                app.core.showErrors { try $0.clearRecentHistory(tracker: tracker.id, period: period) }
                app.historyChanged()
            }
            Button(T.common.cancel, role: .cancel) {}
        } message: { _ in
            Text(T.settings.clearHistoryText(tracker: tracker.site))
        }
        .task(id: "\(app.historyRevision) \(settings.groupsHistory) \(filter) \(query)") { await load() }
    }

    /// What is shown stays until the other list is there.
    private func load() async {
        do {
            let (numbers, found, lines) = try await app.core.runInBackground { [tracker, query, filter] core in
                let found = try core.history(tracker: tracker.id, title: query, filter: filter, skip: 0, limit: Self.page)
                return (try core.readingTotals(tracker: tracker.id), found, try Self.days(found, core))
            }
            guard !Task.isCancelled else { return }
            (totals, entries, days, loadError) = (numbers, found, lines, nil)
            listRevision += 1
            isComplete = found.count < Self.page
        } catch {
            error.core.log()
            loadError = error.core
        }
    }

    /// The days they were read on, each by the clock of its time.
    private nonisolated static func days(_ entries: [HistoryEntry], _ core: Vendetta) throws -> [HistoryDay] {
        try core.historyDays(entries: entries, clock: Dates.clock)
    }

    private func date(_ entry: HistoryEntry) -> Date { Date(timeIntervalSince1970: TimeInterval(entry.progress.readAt)) }

    private func loadMore() async {
        let (mine, before) = (listRevision, entries)
        let next = try? await app.core.runInBackground { [tracker, query, filter] core in
            let found = core.logErrors { try $0.history(tracker: tracker.id, title: query, filter: filter, skip: UInt32(before.count), limit: Self.page) } ?? []
            return (found, core.logErrors { try Self.days(before + found, $0) })
        }
        guard mine == listRevision, !Task.isCancelled else { return }
        entries = before + (next?.0 ?? [])
        if let lines = next?.1 { days = lines }
        isComplete = (next?.0.count ?? 0) < Self.page
    }

    private func text(_ entry: HistoryEntry) -> String {
        let (reading, page) = (entry.progress, entry.progress.page + 1)
        return reading.isFinished ? reading.name : reading.pageCount > 0 ? T.history.atPageOf(chapter: reading.name, page: page, pages: reading.pageCount) : T.history.atPage(chapter: reading.name, page: page)
    }
    /// Stands first in a row, so that the times are below each other.
    private func time(_ entry: HistoryEntry) -> String { date(entry).formatted(.dateTime.hour().minute().locale(Texts.locale)) }

    /// All that was read of a series on a day.
    private func row(_ line: HistoryGroup, _ key: String) -> some View {
        let (entry, earlierCount) = (line.latest, line.earlier.count)
        let chapters = ([entry] + line.earlier).map(\.progress.chapter)
        let words = earlierCount == 0 ? text(entry) : T.history.andMore(earlierCount, chapter: text(entry))
        return HStack(spacing: 0) {
            HistoryRow(item: entry.item, text: "\(time(entry)) · \(words)", continues: line.isLatest)
            if earlierCount > 0 {
                let isOpen = expandedGroups.contains(key)
                Button(isOpen ? T.library.fold : T.library.unfold, systemImage: "chevron.down") {
                    withAnimation(.snappy) { if expandedGroups.remove(key) == nil { expandedGroups.insert(key) } }
                }
                .labelStyle(.iconOnly).buttonStyle(.borderless).font(.footnote.weight(.semibold)).foregroundStyle(palette.muted)
                .rotationEffect(.degrees(isOpen ? 180 : 0)).frame(minWidth: 32, minHeight: 44)
            }
        }
        .swipeActions {
            // What a row stands for goes with it.
            Button(T.history.forget, role: .destructive) { clearHistory(series: entry.item.id, settings.groupsHistory ? [] : chapters) }.tint(.red)
        }
        .seriesMenu(entry.item) {
            SeriesMenu(item: entry.item)
            Divider()
            if !settings.groupsHistory {
                RemoveButton(earlierCount == 0 ? T.history.forgetThisChapter : T.history.forgetTheseChapters) { clearHistory(series: entry.item.id, chapters) }
            }
            RemoveButton(T.history.forgetTheWholeSeries) { clearHistory(series: entry.item.id) }
        }
    }
    /// One of those chapters.
    private func singleRow(_ entry: HistoryEntry) -> some View {
        Text("\(time(entry)) · \(text(entry))").font(.footnote).foregroundStyle(palette.muted)
            .padding(.leading, Sizes.cover + Sizes.gap).frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
        .swipeActions { Button(T.history.forget, role: .destructive) { clearHistory(series: entry.item.id, [entry.progress.chapter]) }.tint(.red) }
    }

    private func clearHistory(series: String, _ chapters: [String] = []) {
        app.offerUndo(app.core.showErrors { try $0.clearHistory(tracker: tracker.id, series: series, chapters: chapters) })
        app.historyChanged()
    }
}
