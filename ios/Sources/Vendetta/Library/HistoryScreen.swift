import SwiftUI
import VendettaCore

/// What was read, and what was marked to come back to.
struct HistoryScreen: View {
    let tracker: Tracker
    /// It has a tab of its own.
    var isRoot = false
    @State private var showsBookmarks = false
    @Environment(\.palette) private var palette

    var body: some View {
        Group {
            if showsBookmarks { BookmarkList(tracker: tracker) } else { ReadingList(tracker: tracker) }
        }
        .themedBackground(palette)
        .navigationTitle(T.history.history)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(BarColor())
        .toolbar {
            if isRoot { TrackerToolbarItem(tracker: tracker) }
            ToolbarItem(placement: .principal) {
                Picker("", selection: $showsBookmarks) {
                    Text(T.history.history).tag(false)
                    Text(T.history.bookmarks).tag(true)
                }
                .pickerStyle(.segmented)
                .fixedSize()
            }
        }
    }
}

// parity: history.bookmarks
private struct BookmarkList: View {
    let tracker: Tracker
    @State private var bookmarks: [Bookmark] = []
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        List {
            ForEach(Array(bookmarks.enumerated()), id: \.element) { index, bookmark in
                ChapterLine(item: bookmark.item, text: bookmark.name, time: Text(Date(timeIntervalSince1970: TimeInterval(bookmark.addedAt)), format: .dateTime.day().month()))
                    .swipeActions { Button(T.common.remove, role: .destructive) { remove(bookmark) }.tint(.red) }
                    .contextMenu {
                        SeriesMenu(item: bookmark.item)
                        Divider()
                        Button(T.history.removeBookmark, systemImage: "bookmark.slash", role: .destructive) { remove(bookmark) }
                    }
                    .pageRow(index, palette)
            }
        }
        .pageList()
        .overlay {
            if bookmarks.isEmpty {
                ContentUnavailableView(T.history.noBookmarks, systemImage: "bookmark", description: Text(T.history.holdAChapterInA))
            }
        }
        .onChange(of: app.readings, initial: true) { bookmarks = (try? app.core.bookmarks(tracker: tracker.id, series: nil)) ?? [] }
    }

    private func remove(_ bookmark: Bookmark) {
        app.offer(app.core.attempt { try $0.removeBookmark(tracker: tracker.id, series: bookmark.item.id, chapter: bookmark.chapter) })
        app.historyChanged()
    }
}

/// A chapter with its series, which it opens.
private struct ChapterLine: View {
    let item: SeriesItem
    let text: String
    let time: Text
    /// Whether it can go on from here.
    var continues = false
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app

    var body: some View {
        HStack(spacing: Sizes.gap) {
            line
            // parity: history.continue
            if continues, app.isLinked(item.id) {
                ContinueButton(item: item).labelStyle(.iconOnly).buttonStyle(.borderless).font(.body.weight(.semibold)).frame(minWidth: 32, minHeight: 44)
            }
        }
    }

    private var line: some View {
        Button { perform.series(item, from: "history \(item.id)") } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2)
                    Text(text).font(.footnote).foregroundStyle(palette.muted)
                }
                Spacer(minLength: 0)
                time.font(.caption).foregroundStyle(palette.muted)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

/// What was read on this device, by day.
// parity: history.days, history.remove, history.by-series, history.clear-period
private struct ReadingList: View {
    let tracker: Tracker
    @State private var entries: [HistoryEntry] = []
    @State private var isComplete = false
    @State private var totals: ReadingTotals?
    /// How much of it is about to be cleared.
    @State private var clearing: HistoryPeriod?
    @Environment(AppSettings.self) private var settings
    @State private var query = ""
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    private static let page: UInt32 = 100

    var body: some View {
        @Bindable var settings = settings
        // Reading goes on from the last chapter of a series, not from each of them.
        let latest = Set(Dictionary(entries.map { ($0.item.id, $0.id) }) { first, _ in first }.values)
        let days = Dictionary(grouping: entries) { Calendar.current.startOfDay(for: date($0)) }
        List {
            if let totals, totals.series > 0, query.isEmpty {
                NavigationLink { ReadingStatisticsScreen(tracker: tracker) } label: {
                    LabeledContent { Text(readingTime(totals.seconds)).foregroundStyle(palette.muted) } label: { Text(T.history.statistics).fontWeight(.semibold).foregroundStyle(palette.text) }.font(.subheadline)
                }
                .padding(palette.inset(14)).panel(palette).padding(.horizontal, Sizes.margin).pagePart(top: 8, bottom: 8)
            }
            ForEach(days.keys.sorted(by: >), id: \.self) { day in
                DayHeading(day: Dates.day(day)).pagePart(top: 14, bottom: 4)
                ForEach(Array(days[day]!.enumerated()), id: \.element.id) { index, entry in row(entry, isLatest: latest.contains(entry.id)).pageRow(index, palette) }
            }
            if !isComplete {
                ProgressView().frame(maxWidth: .infinity).pagePart(top: 16, bottom: 16).id(entries.count).onAppear(perform: more)
            }
        }
        .pageList()
        .overlay {
            if entries.isEmpty, isComplete, !query.isEmpty {
                ContentUnavailableView.search(text: query)
            } else if entries.isEmpty, isComplete {
                ContentUnavailableView(T.history.nothingReadYet, systemImage: "clock", description: Text(T.history.chaptersYouReadHereAre))
            }
        }
        .searchable(text: $query)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Toggle(T.history.oneRowPerSeries, systemImage: "rectangle.stack", isOn: $settings.options.groupsHistory)
                    Menu(T.common.clear, systemImage: "trash") {
                        ForEach(HistoryPeriod.allCases, id: \.self) { period in Button(Texts.said(period.label()), role: .destructive) { clearing = period } }
                    }
                    .disabled((totals?.series ?? 0) == 0)
                } label: { Label(T.common.options, systemImage: "ellipsis") }
            }
        }
        .confirmationDialog(clearing == .all ? T.history.clearAllHistory : T.history.clearPeriod(period: clearing?.label() ?? ""), isPresented: Binding(get: { clearing != nil }, set: { if !$0 { clearing = nil } }),
                            titleVisibility: .visible, presenting: clearing) { period in
            Button(T.history.clearHistory, role: .destructive) {
                app.core.attempt { try $0.forgetRecentHistory(tracker: tracker.id, period: period) }
                app.historyChanged()
            }
        } message: { _ in
            Text(T.settings.clearHistoryText(tracker: tracker.site))
        }
        .onChange(of: app.readings, initial: true, start)
        .onChange(of: query, start)
        .onChange(of: settings.groupsHistory, start)
    }

    private func start() {
        (entries, isComplete) = ([], false)
        totals = try? app.core.readingTotals(tracker: tracker.id)
        more()
    }

    private func date(_ entry: HistoryEntry) -> Date { Date(timeIntervalSince1970: TimeInterval(entry.reading.readAt)) }

    private func more() {
        let found = (try? app.core.history(tracker: tracker.id, title: query, skip: UInt32(entries.count), limit: Self.page)) ?? []
        entries += found
        isComplete = found.count < Self.page
    }

    private func row(_ entry: HistoryEntry, isLatest: Bool) -> some View {
        let (reading, page) = (entry.reading, entry.reading.page + 1)
        let text = reading.finished ? reading.name : reading.pages > 0 ? T.history.atPageOf(chapter: reading.name, page: page, pages: reading.pages) : T.history.atPage(chapter: reading.name, page: page)
        return ChapterLine(item: entry.item, text: text, time: Text(date(entry), format: .dateTime.hour().minute().locale(Texts.locale)), continues: isLatest)
        .swipeActions {
            // What a row stands for goes with it.
            Button(T.history.forget, role: .destructive) { forget(series: entry.item.id, chapter: settings.groupsHistory ? nil : entry.reading.chapter) }.tint(.red)
        }
        .contextMenu {
            SeriesMenu(item: entry.item)
            Divider()
            Button(T.history.forgetThisChapter, systemImage: "trash", role: .destructive) { forget(series: entry.item.id, chapter: entry.reading.chapter) }
            Button(T.history.forgetTheWholeSeries, systemImage: "trash", role: .destructive) { forget(series: entry.item.id) }
        }
    }

    private func forget(series: String, chapter: String? = nil) {
        app.offer(app.core.attempt { try $0.forgetHistory(tracker: tracker.id, series: series, chapter: chapter) })
        app.historyChanged()
    }
}

extension HistoryEntry {
    var id: String { "\(item.id) \(reading.chapter)" }
}
