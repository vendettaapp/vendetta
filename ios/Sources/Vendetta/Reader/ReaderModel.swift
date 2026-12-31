import Observation
import UIKit
import VendettaCore

/// The state of an open reader. It starts at a chapter from the tracker's list and continues with the ones around it.
// parity: reader.continuous, reader.position, reader.progress, reader.auto, reader.source
@Observable
final class ReaderModel: Identifiable {
    /// In reading order. Each is the next one of the chapter before it.
    var openChapters: [ReaderChapter]
    var current: ReaderChapter
    /// Counts from 0, without hidden pages.
    var page = 0
    /// The page next to `page` if two are side by side, otherwise the same.
    var lastPage = 0
    /// Whether the reader is between two chapters.
    var isAtTransition = false
    /// Changes when the viewer has to start again at another position.
    var reloadToken = UUID()
    var showsControls = true
    /// When scrolling or a page turn last hid the controls.
    @ObservationIgnored private var controlsHiddenAt = Date.distantPast
    // parity: reader.late-taps
    func hideControls() {
        showsControls = false
        controlsHiddenAt = .now
    }
    /// Whether a held finger magnifies the page. `magnifierPoint` is a part of the screen, from 0 to 1.
    var isMagnifying = false {
        didSet { if isMagnifying != oldValue { openChapters.flatMap(\.pages).forEach { $0.setMagnified(isMagnifying) } } }
    }
    var magnifierPoint = CGPoint(x: 0.5, y: 0.5)
    /// The chapter for which the user is picking the right chapter of a source.
    var chapterToMatch: ReaderChapter?
    /// The page with an open menu.
    var menuPage: ReaderPage?
    /// The selection of what to hide everywhere.
    var eraseDraft: EraseDraft?
    var pageCrop: PageCrop?
    var comparison: SourceComparison?
    /// Only the first one is visible. The others wait.
    var notices: [ReaderNotice] = []
    /// The picture of the tap zones, in the user's first chapter.
    var tapZonesTutorial: VendettaCore.Illustration?
    /// The chapter with open comments.
    var openComments: CommentsPresentation?
    /// The last chapter of the series, if the user can mark the series as completed after it.
    var completionChapter: Chapter?
    var wantsClose = false
    /// The series to open when the reader is closed.
    @ObservationIgnored var nextSeries: SeriesItem?
    /// Whether the reader was opened from the series page.
    @ObservationIgnored var isFromSeries = true
    // parity: reader.series-page
    func showSeries() { if isFromSeries { wantsClose = true } else { app.show(item.id, of: tracker) } }
    var isAutomatic = false {
        didSet {
            if isAutomatic { continueReading() }
            // Shows the buttons for a moment, so that the user finds them.
            (isAutomaticPaused, lastAutomaticChange) = (false, .now)
            viewer?.setAutomatic(isRunning)
            scheduleAutomaticStop()
        }
    }
    /// Whether automatic reading is on, but paused.
    var isAutomaticPaused = false {
        didSet {
            lastAutomaticChange = .now
            viewer?.setAutomatic(isRunning)
            scheduleAutomaticStop()
        }
    }
    var isRunning: Bool { isAutomatic && !isAutomaticPaused }
    /// Whether nothing was touched for so long that the screen may turn off.
    var isIdle = false
    var keepsAwake: Bool { options.screenTimeout.seconds() != 0 && !isIdle }
    /// When the user last touched or pressed something.
    @ObservationIgnored private var lastInteraction = Date.now
    func recordInteraction() {
        lastInteraction = .now
        if isIdle { isIdle = false }
    }
    // parity: reader.stays-on
    func waitForIdle() async {
        guard keepsAwake, let seconds = options.screenTimeout.seconds() else { return }
        while !Task.isCancelled {
            if isRunning { lastInteraction = .now }
            let left = Double(seconds) + lastInteraction.timeIntervalSinceNow
            if left <= 0 { return isIdle = true }
            try? await Task.sleep(for: .seconds(left))
        }
    }
    @ObservationIgnored private var automaticStop: Task<Void, Never>?
    /// The time counts from the start of automatic reading, or from when it continues.
    // parity: reader.stop-after
    private func scheduleAutomaticStop() {
        automaticStop?.cancel()
        (automaticStop, isIdle) = (nil, false)
        guard isRunning, let seconds = options.autoStopDelay.seconds() else { return }
        automaticStop = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard let self, !Task.isCancelled else { return }
            isAutomatic = false
            isIdle = true
        }
    }
    /// When the user last started, paused or adjusted automatic reading.
    private(set) var lastAutomaticChange = Date.distantPast
    /// Pages that are shown alone although they would fit next to another.
    var unpairedPages: Set<ReaderPage> = []
    /// Whether any two pages are shown next to each other.
    var hasPairs = false
    /// The color of the paper at the edges of the current page.
    var paperColor: UIColor?
    /// `paperColor` with the color filters applied.
    var displayedPaperColor: UIColor? { options.invertsAll() ? paperColor?.inverted : paperColor }
    /// The sources of the series, in the order in which they are tried.
    var links: [SourceLink]
    /// The source that the series uses by default.
    @ObservationIgnored var preferredLink: SourceLink?
    /// The source that the user picked in the reader. It is preferred over a download from another source.
    @ObservationIgnored var pickedLink: SourceLink?
    /// The same until a chapter is open, which shows whether it works.
    @ObservationIgnored var untestedLink: SourceLink?
    private(set) var bookmarks: Set<String> = []
    private var favorites: [FavoritePage] = []
    /// The mode that "Automatic" stands for in this series.
    var defaultMode: ReaderMode
    /// The average reading time of a page in this series.
    @ObservationIgnored private(set) lazy var secondsPerPage: Double? = app.core.logErrors { try $0.averageSecondsPerPage(tracker: tracker, series: item.id) }
    /// The group of the chapter that was read before this one.
    @ObservationIgnored var lastGroup: String?

    /// The chapter on the website of its source, or on the tracker's if the source has none.
    var chapterUrl: URL? { current.url }

    /// The position before a jump.
    var returnPosition: ReturnPosition?

    let item: SeriesItem
    /// Newest first.
    private(set) var chapters: [Chapter]
    /// Replaces the cached chapter list with the current one.
    func updateChapters(_ chapters: [Chapter]) {
        guard chapters.contains(where: { $0.id == current.id }) else { return }
        self.chapters = chapters
        session.updateChapters(chapters: chapters)
        viewer?.reload()
    }
    /// Decides what counts as read, what to save and what to load.
    @ObservationIgnored let session: ReadingSession
    /// The conditions that the session was told last.
    @ObservationIgnored var sessionConditions: SessionConditions?
    /// Whether the current chapter already has progress. The session needs no more reports from within a page then.
    @ObservationIgnored var hasCountedProgress = false
    @ObservationIgnored let loader = PageLoader()
    /// Whether pages are put back together from the images of this series.
    @ObservationIgnored var rebuildsPages: Bool
    @ObservationIgnored let direction: ReadingDirection?
    /// What was hidden everywhere at the last lookup.
    @ObservationIgnored var hiddenHashes: [ImageHash] = []
    /// Whether inpainting was possible at the last lookup.
    @ObservationIgnored var canInpaint = false
    @ObservationIgnored weak var viewer: ReaderViewer?
    @ObservationIgnored var offset = 0.0
    /// Where to start, if not at the saved position of the chapter.
    @ObservationIgnored var startPosition: ReadingPosition?
    /// Whether nothing is saved and no tracker is updated.
    var isPrivate: Bool {
        isAlwaysPrivate || privacyCache.value(for: AppSettings.shared.revision) { app.core.logErrors { try $0.isReadingPrivate(tracker: tracker, series: item.id, isMature: isMature) } ?? AppSettings.shared.isPrivate }
    }
    private let isAlwaysPrivate, isMature: Bool
    @ObservationIgnored private let privacyCache = Memoized<Int, Bool>()
    let app: AppModel
    let tracker: String
    private let settings = ReaderSettings.shared
    /// Runs all writes in order, off the main thread.
    static let writeQueue = DispatchQueue(label: "history")

    init(app: AppModel, tracker: String, item: SeriesItem, isMature: Bool, direction: ReadingDirection?, chapters: [Chapter], links: [SourceLink], chapter: Chapter, isPrivate: Bool = false) {
        (isAlwaysPrivate, self.isMature) = (isPrivate, isMature)
        (self.app, self.tracker, self.item, self.chapters, self.links, preferredLink) = (app, tracker, item, chapters, links, links.first)
        current = ReaderChapter(chapter)
        openChapters = []
        rebuildsPages = app.core.logErrors { try $0.rebuildsPages(tracker: tracker, series: item.id, direction: direction) } ?? false
        self.direction = direction
        session = ReadingSession(chapters: chapters, history: app.core.logErrors { try $0.seriesHistory(tracker: tracker, series: item.id) } ?? [],
                                 unread: app.core.logErrors { try $0.chaptersMarkedUnread(tracker: tracker, series: item.id) } ?? [],
                                 filtered: app.core.logErrors { try $0.filteredChapters(tracker: tracker, series: item.id, chapters: chapters) } ?? [], direction: direction,
                                 // Several pages in one image have the shape of a long strip.
                                 wasLongStrip: !rebuildsPages && app.core.logErrors { try $0.wasLongStrip(tracker: tracker, series: item.id) } == true)
        defaultMode = session.defaultMode()
        bookmarks = Set((app.core.logErrors { try $0.bookmarks(tracker: tracker, series: item.id) } ?? []).map(\.chapter))
        openChapters = [current]
        loadFavorites()
        loader.onSizeChanged = { [weak self] page in
            guard let self else { return }
            if let heightRatio = page.heightRatio, session.recordPageSize(chapter: page.chapter, page: UInt32(page.sourceIndex), pageCount: UInt32(self.chapter(page.chapter)?.allPages.count ?? 0), heightRatio: heightRatio) {
                defaultMode = session.defaultMode()
                if !isPrivate { app.core.logErrors { try $0.cacheLongStrip(tracker: tracker, series: item.id, isLongStrip: defaultMode.isLongStrip()) } }
                if options.mode == .automatic, let notice = session.modeNotice() { showNotice(notice) }
            }
            viewer?.pageSizeChanged(page)
        }
        loader.onErased = { [weak self] in self?.pageErased($0) }
        loader.onPartialMatch = { [weak self] in self?.shareNeighborMatch($0, $1) }
        loader.onUrlsExpired = { [weak self] id in
            guard let self, let chapter = self.chapter(id) else { return }
            runWhileOpen { await self.refreshPageUrls(chapter) }
        }
        updateHiddenParts()
        load(current)
        app.reader = self
    }

    // MARK: Settings

    /// Settings that are changed in the reader only apply to this series.
    var scope: ReaderScope { .series(tracker: tracker, id: item.id) }
    /// The type of the series, which can have its own settings. Nil if it is unknown.
    @ObservationIgnored private(set) lazy var seriesKind: SeriesKind? = app.core.logErrors { try $0.seriesKind(tracker: tracker, series: item.id) }
    var options: ReaderOptions { settings[scope] }
    var mode: ReaderMode {
        let selectedMode = options.mode
        return selectedMode == .automatic ? defaultMode : selectedMode
    }
    func renderOptions(_ page: ReaderPage, _ region: PageRegion = .whole) -> RenderOptions {
        let options = options
        let processing = options.pageProcessing(mode: mode)
        let neighbor = processing.matchesChapter ? viewer?.adjacentPages(page).pages.first { $0 != page } : nil
        return RenderOptions(region: region, processing: processing, sharpensImage: options.sharpensImages, fullSize: options.fullSize, neighbor: neighbor.map { UInt32($0.sourceIndex) })
    }

    func toggleBookmark(_ chapter: Chapter) {
        let isNew = !bookmarks.contains(chapter.id)
        let isDone = app.core.showErrors { try $0.setBookmarks(tracker: tracker, item: item, chapters: [NamedChapter(id: chapter.id, name: chapter.name)], isOn: isNew) } != nil
        guard isDone else { return }
        if isNew { bookmarks.insert(chapter.id) } else { bookmarks.remove(chapter.id) }
    }

    /// The favorite page that the visible part of `page` belongs to.
    func favorite(_ page: ReaderPage) -> FavoritePage? { findFavoritePage(pages: favorites, chapter: page.chapter, page: UInt32(page.sourceIndex), centerY: visibleCenter(of: page)) }
    /// Adds the visible part to the favorite pages, or removes it.
    // parity: reader.favorite-pages
    func toggleFavorite(_ page: ReaderPage) async {
        if let favorite = favorite(page) {
            guard app.core.showErrors({ try $0.removeFavoritePages(ids: [favorite.id]) }) != nil else { return }
            showNotice(.favoriteRemoved)
        } else {
            do {
                let centerY = visibleCenter(of: page)
                let (image, chapter) = (try await loader.favoriteImage(page, centerY: centerY), chapter(page.chapter))
                let favorite = FavoritePage(id: "", item: item, chapter: page.chapter, chapterName: chapter?.chapter.name ?? "", page: UInt32(page.sourceIndex), pageCount: UInt32(chapter?.sourcePageCount ?? 0),
                                       centerY: favoriteCropCenter(heightRatio: Double(page.heightRatio ?? 1), centerY: centerY), imageUrl: nil, addedAt: 0)
                showNotice(.favoriteAdded(page: try app.core.addFavoritePage(tracker: tracker, page: favorite, image: image)))
            } catch { return error.core.tell() }
        }
        if AppSettings.shared.vibrates { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
        loadFavorites()
    }
    func loadFavorites() { favorites = (app.core.logErrors { try $0.favoritePages(tracker: tracker, series: item.id, query: "") } ?? []).flatMap(\.pages) }

    /// Retries what failed without a connection.
    // parity: reader.retry-all
    func connectionRestored() {
        loader.retryAll()
        for chapter in openChapters { if case .failed(.Network) = chapter.state { retry(chapter) } }
    }

    /// The series in the library, with its score.
    // parity: reader.score
    var libraryEntry: LibraryEntry? { app.tracker?.id == tracker ? app.library?.entry(item.id) : nil }
    var tracking: TrackingOptions? { app.tracker?.tracking }
    func updateTracking(_ update: (inout Tracking) -> Void) {
        guard let libraryEntry, let library = app.library else { return }
        var tracking = libraryEntry.tracking
        update(&tracking)
        library.set(tracking, for: libraryEntry.item)
        updateHistory()
    }

    /// Whether the end of a chapter offers to add the series to the library.
    // parity: reader.add-at-end
    var canBeAdded: Bool { libraryEntry == nil && app.tracker?.id == tracker && app.library != nil && !isPrivate }
    func addToLibrary(_ chapter: Chapter) { app.library?.readUpTo(chapter, of: item) }
    /// The title of a chapter, unless the settings hide it as a spoiler.
    // parity: reader.hidden-titles
    func title(of chapter: Chapter) -> String? { AppSettings.shared.chapterTitles.showsTitle(isRead: isRead(chapter)) ? chapter.subtitle : nil }

    /// Searches by number or title. Hidden titles aren't searched.
    func chapters(matching text: String) -> [Chapter] {
        if text.isEmpty { return chapters }
        let searchableChapters = chapters.map { chapter in
            var chapter = chapter
            chapter.subtitle = title(of: chapter)
            return chapter
        }
        let chaptersById = Dictionary(chapters.map { ($0.id, $0) }) { first, _ in first }
        return searchChapters(chapters: searchableChapters, text: text).compactMap { chaptersById[$0] }
    }

    /// The file name for a shared page.
    func fileName(of page: ReaderPage) -> String { sharedPageName(series: item.title, chapter: chapter(page.chapter)?.chapter.name, page: UInt32(page.sourceIndex)) }

    // parity: reader.cover
    func useAsCover(_ page: ReaderPage) async {
        do {
            let image = try await loader.cover(page, centerY: visibleCenter(of: page))
            showNotice(try app.core.usePageAsCover(tracker: tracker, series: item.id, picture: image))
            app.coversChanged()
            if AppSettings.shared.vibrates { UINotificationFeedbackGenerator().notificationOccurred(.success) }
        } catch { error.core.tell() }
    }

    /// Runs `work` until the reader is closed.
    func runWhileOpen(_ work: @escaping () async -> Void) {
        lastTaskId += 1
        let id = lastTaskId
        openReaderTasks[id] = Task {
            await work()
            openReaderTasks[id] = nil
        }
    }
    @ObservationIgnored private var openReaderTasks: [Int: Task<Void, Never>] = [:]
    @ObservationIgnored private var lastTaskId = 0

    func close() {
        if app.reader === self { app.reader = nil }
        Logbook.add(.normal, .reader, "The reader is closed on page \(page + 1) of \(current.pages.count)")
        saveProgress()
        openChapters.forEach { $0.cancelTasks() }
        openReaderTasks.values.forEach { $0.cancel() }
        isAutomatic = false
        isIdle = false
        loader.close(openChapters.flatMap(\.loadedPages))
        let (limit, app, tracker, series) = (Int(AppSettings.shared.pageCacheLimitBytes), app, tracker, item.id)
        Task {
            // Waits for the last write.
            await withCheckedContinuation { done in Self.writeQueue.async { done.resume() } }
            app.readElsewhere()
            app.downloads.cleanUpAfterReading(tracker, series)
            app.downloads.queueAutoDownloads(tracker)
            await PageLoader.trim(to: limit)
        }
    }

    // MARK: What fingers and keys do

    /// Whether a view covers the pages.
    var hasOverlay: Bool { tapZonesTutorial != nil || eraseDraft != nil || pageCrop != nil || comparison != nil }
    func closeOverlay() { (tapZonesTutorial, eraseDraft, pageCrop, comparison) = (nil, nil, nil, nil) }

    var state: ReaderState {
        ReaderState(mode: mode, showsControls: showsControls, isAutomatic: isAutomatic, isZoomed: viewer?.isZoomed == true, secondsSinceControlsHid: -controlsHiddenAt.timeIntervalSinceNow)
    }
    /// Runs an action. Those that need a point on a page are handled by the gestures.
    func perform(_ action: InputAction) {
        recordInteraction()
        switch action {
        case .toggleControls: showsControls.toggle()
        case .forward: turn(1)
        case .back: turn(-1)
        case .nextChapter: next(after: current.chapter).map(open)
        case .previousChapter: previous(before: current.chapter).map(open)
        case .toggleAutomaticReading: if isAutomatic { isAutomaticPaused.toggle() } else { isAutomatic = true }
        case .close: wantsClose = true
        case .menu, .toggleFavoritePage, .zoom, .magnify, .nothing: break
        }
    }
    @ObservationIgnored private var lastKeyPress: (key: ReaderKey, at: Date)?
    /// Handles a volume key. A held key arrives repeatedly, which can only be told by the time between two presses.
    func press(_ key: ReaderKey) {
        let isRepeat = lastKeyPress.map { $0.key == key && $0.at.timeIntervalSinceNow > -0.15 } ?? false
        lastKeyPress = (key, .now)
        if let action = options.inputAction(input: .key(key: key, isRepeat: isRepeat), state: state) { perform(action) }
    }
    // parity: reader.auto-speed
    func changeSpeed(raisesNumber: Bool) {
        lastAutomaticChange = .now
        app.core.showErrors { try $0.changeSpeed(mode: mode, raisesNumber: raisesNumber) }
        AppSettings.shared.reload()
        viewer?.setAutomatic(isRunning)
    }
    func turn(_ step: Int) {
        continueReading()
        viewer?.turn(step)
    }
}
