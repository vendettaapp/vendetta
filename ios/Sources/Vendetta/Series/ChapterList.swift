import SwiftUI
import VendettaCore

extension EnvironmentValues {
    /// The series whose screen this is, as the library would store it.
    @Entry var seriesItem: SeriesItem? = nil
    /// What the series is read with, the preferred one first.
    @Entry var sourceLinks: [SourceLink] = []
    /// Goes up when the screen is pulled down.
    @Entry var refreshes = 0
}

extension EnvironmentValues {
    private struct LinkSourceKey: EnvironmentKey {
        nonisolated(unsafe) static let defaultValue: () -> Void = {}
    }
    /// Lets the user pick a source for the series on screen.
    var linkSource: () -> Void {
        get { self[LinkSourceKey.self] }
        set { self[LinkSourceKey.self] = newValue }
    }
    private struct GoToRowKey: EnvironmentKey {
        nonisolated(unsafe) static let defaultValue: (String) -> Void = { _ in }
    }
    /// Scrolls the screen to a row with this id.
    var goToRow: (String) -> Void {
        get { self[GoToRowKey.self] }
        set { self[GoToRowKey.self] = newValue }
    }
}

// parity: chapters.list, chapters.language, chapters.mark-read
struct ChapterList: View {
    let series: String
    let languages: [String]

    @State private var chapters: [Chapter]?
    /// What `chapters` belongs to.
    @State private var loaded: String?
    @State private var error: CoreError?
    @State private var opened: Chapter?
    @State private var commented: OpenedComments?
    @State private var views = Remembered<ViewKey, ChapterView?>()
    @State private var chosen = Remembered<String, String>()
    /// Goes up with every new list of chapters, and when a rule about groups changed.
    @State private var changes = 0
    @State private var filter = ChapterFilter.all
    @State private var showsOptions = false
    /// When the next one should come out.
    @State private var expected: String?
    /// The one that was looked for.
    @State private var marked: String?
    @State private var showing: Task<Void, Never>?
    @Environment(\.goToRow) private var goToRow
    @Environment(ChapterSelection.self) private var selection
    @Environment(ReadingStart.self) private var start
    @Environment(\.sourceLinks) private var links
    @Environment(\.linkSource) private var linkSource
    @Environment(\.refreshes) private var refreshes
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app
    @Environment(\.perform) private var perform
    @Environment(\.palette) private var palette
    @Environment(\.seriesItem) private var item
    @Environment(\.seriesInfo) private var info

    /// What the core's answer depends on.
    private struct ViewKey: Equatable {
        let changes, settings, readings, downloads: Int
        let tracking: Tracking?
        let filter: ChapterFilter
    }
    private var view: ChapterView? {
        guard let tracker = app.tracker?.id, let chapters, loaded == language else { return nil }
        let key = ViewKey(changes: changes, settings: settings.changes, readings: app.readings, downloads: filter == .downloaded ? app.downloads.changes : 0, tracking: app.library?.entry(series)?.tracking, filter: filter)
        return views.value(for: key) { try? app.core.chapterView(tracker: tracker, series: series, chapters: chapters, filter: filter) }
    }

    private var language: String {
        chosen.value(for: "\(settings.changes) \(languages)") { (try? app.core.chapterLanguage(languages: languages)) ?? "en" }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let chapters, let view {
                controls(view.readable.count).disabled(selection.isOn).padding(.horizontal, Sizes.margin).padding(.bottom, expected == nil ? 6 : 0)
                // parity: chapters.expected
                if let expected { Text(expected).font(.caption).foregroundStyle(palette.muted).padding(.horizontal, Sizes.margin).padding(.bottom, 10) }
                if view.shown.isEmpty {
                    if chapters.isEmpty {
                        ContentUnavailableView(T.chapters.noChapters, systemImage: "book.closed", description: Text(T.chapters.nothingIsOutInThis))
                    } else {
                        switch filter {
                        case .all: ContentUnavailableView(T.chapters.onlyHiddenGroups, systemImage: "eye.slash", description: Text(T.chapters.allChaptersAreFromGroups))
                        case .unread: ContentUnavailableView(T.chapters.allRead, systemImage: "checkmark")
                        case .bookmarked: ContentUnavailableView(T.chapters.noBookmarks, systemImage: "bookmark")
                        case .downloaded: ContentUnavailableView(T.chapters.noDownloads, systemImage: "arrow.down.circle")
                        }
                    }
                }
                let known = Dictionary(chapters.map { ($0.id, $0) }) { a, _ in a }
                let downloads = app.tracker.map { app.downloads.states($0.id, series) } ?? [:]
                LazyVStack(spacing: 0) {
                    ForEach(Array(view.shown.enumerated()), id: \.element.id) { index, row in
                        if let chapter = known[row.id] {
                            if row.missingAbove > 0 { missing(Int(row.missingAbove)) }
                            ChapterRow(chapter: chapter, row: row, download: downloads[row.id], isSelected: selection.isOn ? selection.ids.contains(row.id) : nil) {
                                if selection.isOn { selection.toggle(row.id) } else { open(chapter) }
                            }
                            .background(palette.link.opacity(marked == row.id ? 0.25 : 0))
                            .striped(index, palette)
                            .contextMenu { menu(chapter, row, view, known, downloads[row.id]) }
                            if !palette.style.isStriped { Divider().padding(.leading, 16) }
                        }
                    }
                }
            } else if let error {
                // Another language may still load.
                controls(nil).padding(.horizontal, Sizes.margin)
                ErrorView(error: error, compact: true) { await load() }
            } else {
                PlaceholderView(shape: .shape(.compact))
            }
        }
        .task(id: "\(language) \(refreshes)") { await load() }
        .sheet(isPresented: $showsOptions) {
            if let tracker = app.tracker, let chapters {
                ChapterOptionsSheet(tracker: tracker.id, series: series, chapters: chapters, filter: $filter, changed: { changes += 1 }, next: view?.resume?.id, go: show).environment(\.palette, palette)
            }
        }
        .sheet(item: $commented) { CommentsSheet(page: $0.page) }
        .sheet(item: Binding(get: { opened.map(Opened.init) }, set: { opened = $0?.chapter })) { opened in
            ChapterSheet(chapter: opened.chapter, series: series, link: links.isEmpty && info != nil ? {
                self.opened = nil
                linkSource()
            } : nil) { page in
                self.opened = nil
                perform.open(.page(page))
            }
        }
        .onChange(of: StartKey(place: view?.resume, links: links, item: item, reading: info?.reading, isMature: info?.mature, changes: changes), initial: true) {
            guard let view, let chapters else { return }
            guard let place = view.resume, let chapter = chapters.first(where: { $0.id == place.id }), let reader = reader(at: chapter) else { return start.offer(nil, chapters: links.isEmpty ? [] : chapters, download: download) }
            start.offer(place.label, chapters: chapters, download: download, reader)
        }
        .onDisappear {
            selection.end()
            showing?.cancel()
            marked = nil
        }
    }

    private struct StartKey: Equatable {
        let place: ResumeChapter?
        let links: [SourceLink]
        let item: SeriesItem?
        let reading: ReadingDirection?
        let isMature: Bool?
        let changes: Int
    }

    /// Scrolls to a chapter and points at it.
    // parity: chapters.go-to
    private func show(_ id: String) {
        if view?.shown.contains(where: { $0.id == id }) != true { filter = .all }
        showing?.cancel()
        showing = Task {
            // The sheet has to be gone.
            guard (try? await Task.sleep(for: .seconds(0.4))) != nil else { return }
            goToRow(id)
            marked = id
            guard (try? await Task.sleep(for: .seconds(1.6))) != nil else { return }
            withAnimation(.easeOut(duration: 0.6)) { marked = nil }
        }
    }

    /// Without a source, there are still the releases to look at.
    private func open(_ chapter: Chapter, isPrivate: Bool = false) {
        guard let reader = reader(at: chapter, isPrivate: isPrivate) else { return opened = chapter }
        start.reading = reader()
    }
    private func reader(at chapter: Chapter, isPrivate: Bool = false) -> (() -> ReaderModel)? {
        guard !links.isEmpty, let tracker = app.tracker, let item, let all = chapters else { return nil }
        // One that was opened from elsewhere may be hidden.
        let readable = Set(view?.readable ?? [])
        let chapters = all.filter { $0.id == chapter.id || readable.contains($0.id) }
        return { [app, info, links] in ReaderModel(app: app, tracker: tracker.id, item: item, isMature: info?.mature == true, direction: info?.reading, chapters: chapters, links: links, chapter: chapter, isPrivate: isPrivate) }
    }

    @ViewBuilder private func menu(_ chapter: Chapter, _ row: ListedChapter, _ view: ChapterView, _ known: [String: Chapter], _ download: DownloadState?) -> some View {
        if selection.isOn {
            if selection.last != nil, selection.last != row.id { Button(T.chapters.selectUpToHere, systemImage: "checkmark.circle") { selection.extend(to: row.id) } }
        } else {
            actions(chapter, row, view, known, download)
        }
    }
    @ViewBuilder private func actions(_ chapter: Chapter, _ row: ListedChapter, _ view: ChapterView, _ known: [String: Chapter], _ download: DownloadState?) -> some View {
        if !links.isEmpty {
            Button(T.chapters.readIt, systemImage: "book.pages") { open(chapter) }
            // parity: chapters.private
            if !settings.isPrivate { Button(T.chapters.readPrivately, systemImage: "eye.slash") { open(chapter, isPrivate: true) } }
        }
        Button(T.chapters.details, systemImage: "info.circle") { opened = chapter }
        // parity: chapters.comments
        CommentMenu(title: T.chapters.comments) { commented = OpenedComments($0, chapter, of: series) }
        GroupMenu(chapter: chapter) { perform.open(.page($0)) }
        Button(row.isBookmarked ? T.chapters.removeBookmark : T.chapters.bookmark, systemImage: row.isBookmarked ? "bookmark.slash" : "bookmark") { bookmark([chapter], !row.isBookmarked) }
        if !row.isRead { Button(T.chapters.markAsRead, systemImage: "checkmark") { mark([chapter]) } }
        let older = view.readable.drop { $0 != chapter.id }.dropFirst().filter(Set(view.unread).contains)
        if !older.isEmpty { Button(T.chapters.markOlderAsRead, systemImage: "checkmark.rectangle.stack") { mark(older.compactMap { known[$0] }) } }
        if row.isRead || row.isRemembered { Button(T.chapters.markAsUnread, systemImage: "arrow.uturn.backward") { unmark([chapter]) } }
        if download != nil {
            Button(T.chapters.removeDownload, systemImage: "trash", role: .destructive) { removeDownloads([chapter]) }
        } else if !links.isEmpty {
            Button(T.chapters.downloadIt, systemImage: "arrow.down.circle") { self.download([chapter]) }
        }
        Button(T.chapters.select, systemImage: "checkmark.circle") {
            withAnimation(.snappy) {
                selection.start(with: row.id, rows: view.shown, downloads: !links.isEmpty) { action, ids in
                    let picked = ids.compactMap { known[$0] }
                    switch action {
                    case .download: self.download(picked)
                    case .read: mark(picked)
                    case .unread: unmark(picked)
                    case .bookmark: bookmark(picked, true)
                    case .removeBookmark: bookmark(picked, false)
                    }
                }
            }
        }
    }

    /// In reading order, whichever way the list goes.
    private func download(_ picked: [Chapter]) { download(picked.map(\.id)) }
    private func download(_ picked: [String]) {
        guard let tracker = app.tracker?.id, let item, let chapters else { return }
        let ids = Set(picked)
        app.downloads.add(chapters.reversed().filter { ids.contains($0.id) }, of: item, tracker: tracker)
    }
    private func removeDownloads(_ picked: [Chapter]) {
        guard let tracker = app.tracker?.id else { return }
        app.downloads.remove(tracker: tracker, series: series, chapters: picked.map(\.id))
    }

    private func bookmark(_ chapters: [Chapter], _ isOn: Bool) {
        guard let tracker = app.tracker?.id, let item else { return }
        for chapter in chapters {
            if isOn {
                app.core.attempt { try $0.addBookmark(tracker: tracker, bookmark: Bookmark(item: item, chapter: chapter.id, name: chapter.name, addedAt: 0)) }
            } else {
                _ = app.core.attempt { try $0.removeBookmark(tracker: tracker, series: series, chapter: chapter.id) }
            }
        }
        app.historyChanged()
    }

    private func missing(_ count: Int) -> some View {
        VStack(spacing: 0) {
            Text(T.counts.missingChapters(count)).font(.caption.weight(.medium)).foregroundStyle(palette.muted).frame(maxWidth: .infinity, minHeight: 32)
            Divider().padding(.leading, 16)
        }
        .background(palette.fill.opacity(0.35))
    }
    /// On this device. Trackers keep one number, which "Mark as Read up to Here" sets.
    private func mark(_ chapters: [Chapter]) {
        guard let tracker = app.tracker?.id, let item else { return }
        let readings = chapters.map { Reading(chapter: $0.id, name: $0.name, page: 0, offset: 0, pages: 0, finished: true, readAt: 0) }
        app.core.attempt { try $0.markRead(tracker: tracker, item: item, chapters: readings) }
        app.historyChanged()
    }
    private func unmark(_ chapters: [Chapter]) {
        guard let tracker = app.tracker?.id else { return }
        app.core.attempt { try $0.markUnread(tracker: tracker, series: series, chapters: chapters.map(\.id)) }
        app.historyChanged()
    }

    private struct Opened: Identifiable {
        let chapter: Chapter
        var id: String { chapter.id }
    }

    private func controls(_ count: Int?) -> some View {
        HStack(spacing: 8) {
            if let count {
                Text(T.counts.chapters(count)).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
            }
            Spacer(minLength: 0)
            if languages.count > 1 {
                Menu {
                    Picker(T.chapters.language, selection: Binding(get: { language }, set: { settings.chapterLanguage = $0 })) {
                        ForEach(languages.sorted { name($0).localizedCompare(name($1)) == .orderedAscending }, id: \.self) { Text(name($0)).tag($0) }
                    }
                } label: { control(name(language), symbol: "chevron.up.chevron.down") }
            }
            Button { withAnimation(.snappy) { settings.oldestFirst.toggle() } } label: {
                control(settings.oldestFirst ? T.chapters.oldest : T.chapters.newest, symbol: settings.oldestFirst ? "arrow.up" : "arrow.down")
            }
            .buttonStyle(.plain)
            .accessibilityHint(T.chapters.reversesTheOrder)
            if chapters != nil {
                Button { showsOptions = true } label: {
                    Image(systemName: "line.3.horizontal.decrease").chip(on: filter != .all, palette: palette)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(T.chapters.chapterOptions)
            }
        }
        .frame(minHeight: 44)
    }

    private func control(_ text: String, symbol: String) -> some View {
        HStack(spacing: 4) {
            Text(text).lineLimit(1)
            Image(systemName: symbol).font(.caption2.bold())
        }
        .chip(palette: palette)
    }

    private func name(_ code: String) -> String { Texts.locale.localizedString(forIdentifier: code) ?? code }

    private func show(_ found: [Chapter], _ language: String) {
        (chapters, loaded, changes, expected) = (found, language, changes + 1, nextChapterExpected(chapters: found))
    }
    private func load() async {
        guard let tracker = app.tracker?.id else { return }
        let language = language
        error = nil
        if loaded != language, let cached = app.core.cachedChapters(tracker: tracker, series: series, language: language) {
            show(cached.value, language)
            if cached.ageSeconds < 60 { return }
        }
        do {
            let found = try await app.core.chapters(tracker: tracker, series: series, language: language)
            show(found, language)
        } catch {
            // An older list is better than none.
            if !error.isCancellation, loaded != language { self.error = error.core }
        }
    }
}
