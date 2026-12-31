import Foundation
import Observation
import VendettaCore

/// The chapters of the series on screen.
@Observable
final class ChapterListModel {
    let tracker: String
    private(set) var item: SeriesItem
    /// Contains the reading direction and whether the series is for adults, which the reader needs to know.
    private(set) var info: SeriesInfo
    var languages: [String]
    let sources: SourceLinks
    @ObservationIgnored private let app: AppModel
    private var core: Vendetta { app.core }

    init(tracker: String, item: SeriesItem, info: SeriesInfo, languages: [String], sources: SourceLinks, app: AppModel) {
        (self.tracker, self.item, self.info, self.languages, self.sources, self.app) = (tracker, item, info, languages, sources, app)
    }
    /// Replaces the cached details with those that the page of the series has loaded, which can say more.
    func update(_ item: SeriesItem, _ info: SeriesInfo) { (self.item, self.info) = (item, info) }

    private(set) var chapters: [Chapter]?
    private(set) var error: CoreError?
    /// What `chapters` belongs to.
    private var loadedLanguage: String?
    // parity: chapters.stay-filtered
    @ObservationIgnored private let stored = Memoized<String, ChapterListOptions>()
    private var optionChanges = 0
    /// Set while the list shows all chapters because of one that the filter leaves out.
    private var ignoresFilter = false
    /// Which chapters show, and in which order. Stays with the series.
    var options: ChapterListOptions {
        get {
            var options = stored.value(for: "\(AppSettings.shared.revision) \(optionChanges)") {
                core.logErrors { try $0.chapterListOptions(tracker: tracker, series: item.id) } ?? AppSettings.shared.options.chapterList
            }
            if ignoresFilter { options.chapterFilter = nil }
            return options
        }
        set {
            core.showErrors { try $0.setChapterListOptions(tracker: tracker, series: item.id, options: newValue) }
            (ignoresFilter, optionChanges) = (false, optionChanges + 1)
        }
    }
    /// Goes up with every new list of chapters, and when a rule about groups changed.
    private var revision = 0
    /// When the next chapter should come out.
    private(set) var expectedRelease: String?
    /// How many chapters came out that no linked source has.
    private(set) var missingInSources: UInt32?
    // parity: chapters.behind
    func dismissMissingInSources() {
        guard let gap = missingInSources else { return }
        core.showErrors { core in
            var options = try core.seriesOptions(tracker: tracker, series: item.id)
            options.acknowledgedMissingCount = gap
            try core.setSeriesOptions(tracker: tracker, series: item.id, options: options)
        }
        missingInSources = nil
    }
    /// The name of the source if it doesn't have the series anymore.
    private(set) var sourceWithoutSeries: String?
    private func loadSourceWithoutSeries() async {
        sourceWithoutSeries = try? await core.runInBackground { [tracker, series = item.id] in try $0.sourceWithoutSeries(tracker: tracker, series: series) }
    }
    var links: [SourceLink] { sources.all }
    var openedChapter: Chapter?
    /// The comments that are open.
    var openComments: CommentsPresentation?
    var showsOptions = false
    /// The reader with the open chapter.
    var activeReader: ReaderModel?
    /// The chapter to scroll to, and the chapter that is highlighted.
    private var requestedScrollTarget: String?
    var highlightedChapter: String?
    private(set) var highlightsTarget = true
    /// The filter may have left it out, and then it isn't on the list yet.
    var scrollTarget: String? { listed?.options == options ? requestedScrollTarget : nil }
    // parity: chapters.go-to
    func scrollTo(_ chapter: String, highlights: Bool = true) {
        if listed?.content.items.contains(where: { $0.id == chapter }) != true { ignoresFilter = true }
        (highlightsTarget, requestedScrollTarget) = (highlights, chapter)
    }
    func scrollFinished() { requestedScrollTarget = nil }
    /// The beginning of the list is far above the screen.
    var isScrolledFar = false
    /// Set while several chapters are being picked.
    var selection: ChapterSelection?

    @ObservationIgnored private let chosen = Memoized<String, String>()
    var language: String {
        chosen.value(for: "\(AppSettings.shared.revision) \(languageRevision) \(languages)") {
            core.logErrors { try $0.chapterLanguage(tracker: tracker, series: item.id, languages: languages) } ?? languages.first ?? ""
        }
    }
    private var languageRevision = 0
    // parity: chapters.language
    func choose(language: String, forAll: Bool) {
        guard core.showErrors({ try $0.setSeriesChapterLanguage(tracker: tracker, series: item.id, language: forAll ? "" : language) }) != nil else { return }
        if forAll { AppSettings.shared.chapterLanguage = language }
        languageRevision += 1
    }

    @ObservationIgnored private let cachedBatches = Memoized<BatchesKey, [DownloadBatch]>()
    private struct BatchesKey: Equatable {
        let chapters: [String]
        let readings, downloads: Int
    }
    /// The choices for downloading several chapters at once, such as the next ten.
    var batches: [DownloadBatch] {
        guard let chapters, !chapters.isEmpty else { return [] }
        return cachedBatches.value(for: BatchesKey(chapters: chapters.map(\.id), readings: app.historyRevision, downloads: downloads.count)) {
            core.logErrors { try $0.downloadBatches(tracker: tracker, series: item.id, chapters: chapters) } ?? []
        }
    }

    /// The chapter list that the core has built, with the chapters that it is for, because both change together.
    nonisolated struct LoadedList: Sendable {
        let content: ChapterListContent
        let language: String
        let options: ChapterListOptions
        let chaptersById: [String: Chapter]

        init(_ content: ChapterListContent, of chapters: [Chapter], in language: String, options: ChapterListOptions) {
            (self.content, self.language, self.options) = (content, language, options)
            chaptersById = Dictionary(chapters.map { ($0.id, $0) }) { a, _ in a }
        }
        func olderUnread(than row: ChapterListItem) -> [Chapter] { content.unreadIds.suffix(Int(row.olderUnreadCount)).compactMap { chaptersById[$0] } }
    }
    private var lastLoaded: LoadedList?
    /// The last list, until a new one is ready. Lists in another language don't count.
    var listed: LoadedList? { lastLoaded.flatMap { $0.language == language ? $0 : nil } }
    /// Where reading goes on. Nothing while there is nothing to read it with.
    var resume: ResumeChapter? { links.isEmpty ? nil : listed?.content.resume }
    /// After a long break, the last chapter that was read.
    var recap: ResumeChapter? { links.isEmpty ? nil : listed?.content.recap }

    /// What the core's answer depends on.
    struct ListKey: Equatable {
        let isCurrent: Bool
        let revision, settings, readings, downloads: Int
        let tracking: Tracking?
        let options: ChapterListOptions
    }
    var listKey: ListKey {
        let options = options
        return ListKey(isCurrent: loadedLanguage == language, revision: revision, settings: AppSettings.shared.revision, readings: app.historyRevision,
                       downloads: options.dependsOnDownloads() ? app.downloads.revision : 0, tracking: app.library?.entry(item.id)?.tracking, options: options)
    }
    /// Builds the chapter list again on a background thread whenever something changed.
    func loadList() async {
        guard let chapters, loadedLanguage == language else { return }
        do {
            let new = try await core.runInBackground { [tracker, series = item.id, options, language] in LoadedList(try $0.chapterList(tracker: tracker, series: series, chapters: chapters, options: options), of: chapters, in: language, options: options) }
            if !Task.isCancelled { lastLoaded = new }
        } catch {
            error.core.log()
            if listed == nil { self.error = error.core }
        }
    }

    /// Goes up when the chapters should be fetched again.
    private(set) var refreshes = 0
    func refresh() { refreshes += 1 }
    func retry() async {
        error = nil
        // They may be here, and only what the core makes of them wasn't.
        if loadedLanguage == language { await loadList() } else { await load() }
    }
    func load() async {
        let requestedLanguage = language
        error = nil
        if loadedLanguage != requestedLanguage, let cached = try? await core.runInBackground({ [tracker, series = item.id] in $0.cachedChapters(tracker: tracker, series: series, language: requestedLanguage) }) {
            await show(cached.value, requestedLanguage)
            if cached.isFresh { return await fetchProgress(of: cached.value) }
        }
        do {
            // parity: sources.new-page
            let found = try await core.fetchChapters(tracker: tracker, series: item.id, language: requestedLanguage)
            await show(found, requestedLanguage)
            await loadSourceWithoutSeries()
            await fetchProgress(of: found)
        } catch {
            if error.isCancellation { return }
            await loadSourceWithoutSeries()
            // An older list is better than none.
            if loadedLanguage != requestedLanguage { self.error = error.core }
        }
    }
    // parity: sources.server-progress
    private func fetchProgress(of chapters: [Chapter]) async {
        if (try? await core.fetchRemoteProgress(tracker: tracker, series: item.id, chapters: chapters)) == true { app.readElsewhere() }
    }
    private func show(_ found: [Chapter], _ language: String) async {
        let more = try? await core.runInBackground { [tracker, series = item.id] in (next: $0.expectedReleaseText(tracker: tracker, series: series, chapters: found), gap: $0.logErrors { try $0.missingInSourcesCount(tracker: tracker, series: series) }) }
        // The user may have picked another one since.
        guard language == self.language, !Task.isCancelled else { return }
        (chapters, loadedLanguage, revision, expectedRelease, missingInSources) = (found, language, revision + 1, more?.next, more?.gap)
    }
    /// Another setting can change what chapters have, such as comments.
    func reloadCached() async {
        guard let loadedLanguage, let cached = try? await core.runInBackground({ [tracker, series = item.id] in $0.cachedChapters(tracker: tracker, series: series, language: loadedLanguage) }) else { return }
        await show(cached.value, loadedLanguage)
    }
    var downloads: [String: DownloadState] { app.downloads.states(tracker, item.id) }
    /// In reading order, whichever way the list goes.
    func download(_ picked: [Chapter]) {
        let ids = Set(picked.map(\.id))
        app.downloads.add((chapters ?? []).reversed().filter { ids.contains($0.id) }, of: item, tracker: tracker)
    }
    func removeDownload(_ chapter: Chapter) { app.downloads.remove(tracker: tracker, series: item.id, chapters: [chapter.id]) }
    func groupSettingsChanged() { revision += 1 }

    /// The one whose number is asked for, and what was typed.
    var renumberedChapter: Chapter?
    var typedNumber = ""
    /// Nothing for one that doesn't count as a chapter.
    // parity: chapters.correct-number
    func setNumber(_ number: String?, of chapter: Chapter) {
        app.offerUndo(core.showErrors { try $0.setChapterNumber(tracker: tracker, series: item.id, chapter: chapter, number: number) })
        app.librariesChanged()
        Task { await reloadCached() }
    }
    // parity: chapters.ignore-gap
    func ignoreGap(between ids: [String]) {
        app.offerUndo(core.showErrors { try $0.ignoreGap(tracker: tracker, series: item.id, chapters: chapters ?? [], ids: ids) })
        Task { await reloadCached() }
    }
    func resetIgnoredGaps() {
        core.showErrors { try $0.resetIgnoredGaps(tracker: tracker, series: item.id) }
        Task { await reloadCached() }
    }

    func bookmark(_ chapters: [Chapter], _ isOn: Bool) {
        core.showErrors { try $0.setBookmarks(tracker: tracker, item: item, chapters: chapters.map { NamedChapter(id: $0.id, name: $0.name) }, isOn: isOn) }
        app.historyChanged()
    }
    /// On this device. Trackers keep one number, which "Mark as Read up to Here" sets.
    func markRead(_ chapters: [Chapter]) {
        app.offerUndo(core.showErrors { try $0.markChaptersRead(tracker: tracker, item: item, chapters: chapters.map { NamedChapter(id: $0.id, name: $0.name) }) })
        app.readElsewhere()
    }
    func markUnread(_ chapters: [Chapter]) {
        app.offerUndo(core.showErrors { try $0.markChaptersUnread(tracker: tracker, series: item.id, chapters: chapters.map(\.id)) })
        app.readElsewhere()
    }

    func showComments(_ site: CommentsProvider, _ chapter: Chapter) { openComments = CommentsPresentation(site, chapter, of: item.id) }

    private(set) var isFindingSource = false
    /// Opens when the page about it has closed.
    @ObservationIgnored private var chapterAwaitingSource: Chapter?
    /// Finds a source that certainly has the series, and opens the chapter with it unless the page was closed meanwhile.
    // parity: series.find-source
    private func findSource(_ chapter: Chapter) {
        guard AppSettings.shared.linksSourcesAutomatically, !isFindingSource else { return }
        isFindingSource = true
        Task {
            if let undo = try? await core.linkMatchingSource(tracker: tracker, series: item.id, titles: [info.title] + info.altTitles) {
                app.offerUndo(undo)
                sources.sourceFound()
                if openedChapter == chapter { (chapterAwaitingSource, openedChapter) = (chapter, nil) }
            }
            isFindingSource = false
        }
    }
    func closed() {
        guard let chapter = chapterAwaitingSource else { return }
        chapterAwaitingSource = nil
        open(chapter)
    }

    // parity: reader.prepares
    func preload(_ next: String?) async {
        guard activeReader == nil, !links.isEmpty, let chapter = chapters?.first(where: { $0.id == next }),
              // A user who is only passing by doesn't stay for long.
              (try? await Task.sleep(for: .seconds(1))) != nil,
              let pages = try? await core.preloadChapter(tracker: tracker, series: item.id, chapter: chapter, links: links, isMetered: Connection.shared.isExpensive),
              !Task.isCancelled else { return }
        await PageLoader.preload(chapter.id, pages)
    }

    /// Without a source, there are still the releases to look at.
    func open(_ chapter: Chapter, isPrivate: Bool = false, fromFirstPage: Bool = false) {
        guard !links.isEmpty else {
            openedChapter = chapter
            return findSource(chapter)
        }
        // One that was opened from elsewhere may be hidden.
        let readable = Set(listed?.content.readableIds ?? [])
        activeReader = ReaderModel(app: app, tracker: tracker, item: item, isMature: info.mature, direction: info.reading, chapters: (chapters ?? []).filter { $0.id == chapter.id || readable.contains($0.id) }, links: links, chapter: chapter, isPrivate: isPrivate)
        if fromFirstPage { activeReader?.startPosition = ReadingPosition(page: 0, pageCount: 0, pageOffset: 0) }
    }
    func open(_ place: ResumeChapter) { if let chapter = chapters?.first(where: { $0.id == place.id }) { open(chapter) } }
}
