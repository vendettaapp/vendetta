import SwiftUI
import VendettaCore

/// What came out lately of the series that are being read, and what should come out soon, by day.
// parity: library.releases, library.expected
struct ReleasesScreen: View {
    let tracker: Tracker
    @State private var showsExpected = false
    /// Nothing until it is known, instead of saying that there is nothing.
    @State private var days: [AgendaDay]?
    @State private var categories: [String] = []
    /// The only category that shows, or nil for all.
    @State private var category: String?
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        List {
            // parity: library.releases-category
            if let category {
                Button { self.category = nil } label: {
                    HStack(spacing: 6) {
                        Text(category)
                        Image(systemName: "xmark").font(.caption2.bold())
                    }
                    .chip(on: true, palette: palette)
                }
                .buttonStyle(.plain).accessibilityLabel(T.common.removeNamed(name: category))
                .padding(.horizontal, Sizes.margin).pagePart(top: 8, bottom: 4)
            }
            ForEach(days ?? [], id: \.self) { day in
                DayHeading(day: day.title ?? Date(timeIntervalSince1970: TimeInterval(day.timestamp)).text(date: .complete, time: .omitted)).pagePart(top: 14, bottom: 4)
                ForEach(Array(day.rows.enumerated()), id: \.element) { index, row in
                    HistoryRow(item: row.item, text: row.text, continues: !showsExpected && !row.isRead, isMuted: row.isRead)
                        .seriesMenu(row.item) { SeriesMenu(item: row.item) }
                        .swipeToAct(left: swipe(settings.options.swipeLeft, row), right: swipe(settings.options.swipeRight, row), background: palette.background)
                        .pageRow(index, palette)
                }
            }
        }
        .pageList()
        .overlay {
            if days?.isEmpty == true {
                ContentUnavailableView(showsExpected ? T.agenda.nothingExpected : T.agenda.nothingNew, systemImage: "calendar", description: Text(showsExpected ? T.agenda.nothingExpectedText : T.agenda.nothingNewText))
            }
        }
        .refreshable { await app.library?.refresh(force: true) }
        .themedBackground(palette)
        .navigationTitle(T.library.newChapters)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(BarColor())
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("", selection: $showsExpected) {
                    Text(T.agenda.out).tag(false)
                    Text(T.agenda.expected).tag(true)
                }
                .pickerStyle(.segmented)
                .fixedSize()
            }
            if !categories.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        Picker(T.library.categories, selection: $category) {
                            Text(T.library.all).tag(String?.none)
                            ForEach(categories, id: \.self) { Text($0).tag(Optional($0)) }
                        }
                    } label: { Label(T.library.categories, systemImage: "line.3.horizontal.decrease") }
                }
            }
        }
        .onChange(of: showsExpected) { days = nil }
        .task(id: "\(showsExpected) \(category ?? "") \(app.library?.revision ?? 0) \(app.historyRevision)") {
            let offset = Int32(TimeZone.current.secondsFromGMT())
            let found = try? await app.core.runInBackground { [tracker, showsExpected, category] in
                $0.logErrors {
                    (days: try showsExpected ? $0.expectedReleases(tracker: tracker.id, category: category, offset: offset) : $0.newReleases(tracker: tracker.id, category: category, offset: offset),
                     categories: try $0.releaseCategories(tracker: tracker.id))
                }
            }
            if let found, !Task.isCancelled { (days, categories) = (found.days, found.categories) }
        }
    }

    /// The same as in the list of chapters, with all chapters of the row.
    // parity: library.releases-swipe
    private func swipe(_ swipe: ChapterSwipe, _ row: AgendaRow) -> SwipeAction? {
        guard !row.chapters.isEmpty else { return nil }
        let ids = row.chapters.map(\.id), downloads = app.downloads.states(tracker.id, row.item.id)
        guard let act = chapterSwipeAction(swipe: swipe, isRead: row.isRead, isBookmarked: row.isBookmarked, isDownloadedOrQueued: ids.allSatisfy { downloads[$0] != nil }, hasSource: row.hasSource) else { return nil }
        return SwipeAction(act, palette) {
            switch act {
            case .read:
                app.offerUndo(app.core.showErrors { try $0.markChaptersRead(tracker: tracker.id, item: row.item, chapters: row.chapters) })
                app.readElsewhere()
            case .unread:
                app.offerUndo(app.core.showErrors { try $0.markChaptersUnread(tracker: tracker.id, series: row.item.id, chapters: ids) })
                app.readElsewhere()
            case .bookmark, .removeBookmark:
                app.core.showErrors { try $0.setBookmarks(tracker: tracker.id, item: row.item, chapters: row.chapters, isOn: act == .bookmark) }
                app.historyChanged()
            case .download: app.downloads.add(released: ids, of: row.item, tracker: tracker.id)
            case .removeDownload: app.downloads.remove(tracker: tracker.id, series: row.item.id, chapters: ids)
            }
        }
    }
}
