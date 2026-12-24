import Observation
import UIKit
import VendettaCore

/// One sitting: it starts at a chapter from the tracker's list and goes on to the ones around it.
// parity: reader.continuous, reader.position, reader.progress, reader.auto, reader.source
@Observable
final class ReaderModel: Identifiable {
    /// In reading order, without holes.
    var opened: [ReaderChapter]
    var current: ReaderChapter
    /// From 0.
    var page = 0
    /// Between two chapters.
    var isAtTurn = false
    /// Changes when the pages start over at another place.
    var visit = UUID()
    var showsControls = true
    /// The chapter whose counterpart is being picked.
    var choosing: ReaderChapter?
    /// The page whose menu is open.
    var menu: ReaderPage?
    /// The chapter whose comments are open.
    var commented: OpenedComments?
    var wantsClose = false
    var isAutomatic = false {
        didSet {
            if isAutomatic { (isSkimming, hasMoved, origin) = (false, true, nil) }
            // Its buttons are there for a moment, to find them.
            (isHeld, touched) = (false, .now)
            pager?.automate(isRunning)
            stopLater()
        }
    }
    /// Moving by itself, but not right now.
    var isHeld = false {
        didSet {
            touched = .now
            pager?.automate(isRunning)
            stopLater()
        }
    }
    var isRunning: Bool { isAutomatic && !isHeld }
    /// It stopped because its time was over, so the screen may go dark.
    var isAsleep = false
    @ObservationIgnored private var stopping: Task<Void, Never>?
    /// Counts from when it starts or goes on.
    // parity: reader.stop-after
    private func stopLater() {
        stopping?.cancel()
        (stopping, isAsleep) = (nil, false)
        guard isRunning, let seconds = options.stopAfter.seconds() else { return }
        stopping = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard let self, !Task.isCancelled else { return }
            isAutomatic = false
            isAsleep = true
        }
    }
    /// When the reader last did something about it.
    private(set) var touched = Date.distantPast
    /// Pages that stand alone although they would fit next to another.
    var alone: Set<ReaderPage> = []
    /// Two pages are next to each other somewhere.
    var hasPairs = false
    /// What the current page has around its edge.
    var paper: UIColor?
    /// Tried in this order.
    var links: [SourceLink]
    /// The source that was picked here. It goes before chapters that were downloaded from another.
    @ObservationIgnored var chosen: SourceLink?
    var history: [String: Reading] = [:]
    private(set) var bookmarks: Set<String> = []
    /// Marked so, whatever the tracker's number says.
    @ObservationIgnored var unread: Set<String> = []
    /// Tall pages say strip when the tracker doesn't know.
    private var tallest: Double?

    /// The chapter on the website of the source it is read from, or on the tracker's when the source has none.
    var address: URL? { current.address }

    /// Where a jump started.
    struct Origin {
        let chapter: Chapter
        /// Counts from 0, without hidden pages.
        var page: Int
        /// The same as it is remembered.
        let place: Int, total: Int
        let offset: Double
    }
    var origin: Origin?

    let item: SeriesItem
    /// Newest first.
    let chapters: [Chapter]
    @ObservationIgnored let store = PageStore()
    @ObservationIgnored weak var pager: ReaderPager?
    @ObservationIgnored var offset = 0.0
    @ObservationIgnored var since = Date.now
    /// Where to start instead of where the chapter was left.
    @ObservationIgnored var place: (page: Int, pages: Int, offset: Double)?
    /// Whether the last move was along the slider, which isn't reading.
    @ObservationIgnored var isSkimming = false
    /// Whether the reader did anything since the chapter opened, and how far down the page that was.
    @ObservationIgnored var hasMoved = false
    @ObservationIgnored var startOffset = 0.0
    /// Nothing is remembered or told to a tracker.
    var isPrivate: Bool {
        isAlwaysPrivate || privately.value(for: AppSettings.shared.changes) { (try? app.core.readsPrivately(tracker: tracker, series: item.id, isMature: isMature)) ?? AppSettings.shared.isPrivate }
    }
    private let isAlwaysPrivate, isMature: Bool
    @ObservationIgnored private let privately = Remembered<Int, Bool>()
    /// The chapter whose followers were asked for.
    @ObservationIgnored var ahead: String?
    private let direction: ReadingDirection?
    let app: AppModel
    let tracker: String
    private let settings = ReaderSettings.shared
    /// Keeps writes in order, away from the main thread.
    static let writer = DispatchQueue(label: "history")

    init(app: AppModel, tracker: String, item: SeriesItem, isMature: Bool, direction: ReadingDirection?, chapters: [Chapter], links: [SourceLink], chapter: Chapter, isPrivate: Bool = false) {
        (isAlwaysPrivate, self.isMature) = (isPrivate, isMature)
        (self.app, self.tracker, self.item, self.direction, self.chapters, self.links) = (app, tracker, item, direction, chapters, links)
        current = ReaderChapter(chapter)
        opened = []
        let known = (try? app.core.seriesHistory(tracker: tracker, series: item.id)) ?? []
        history = Dictionary(known.map { ($0.chapter, $0) }) { a, _ in a }
        unread = Set((try? app.core.markedUnread(tracker: tracker, series: item.id)) ?? [])
        bookmarks = Set(((try? app.core.bookmarks(tracker: tracker, series: item.id)) ?? []).map(\.chapter))
        opened = [current]
        store.measured = { [weak self] page in
            guard let self else { return }
            if self.direction == nil, let shape = page.shape.map(Double.init), shape > tallest ?? 0 { tallest = shape }
            pager?.measured(page)
        }
        store.hidden = ((try? app.core.hiddenPages()) ?? []).map(\.look)
        store.foundHidden = { [weak self] in self?.drop($0) }
        load(current)
    }

    // MARK: Settings

    var options: ReaderOptions { settings[item.id] }
    var mode: ReaderMode {
        let chosen = options.mode
        return chosen == .automatic ? usual : chosen
    }
    /// What "Automatic" comes down to.
    var usual: ReaderMode {
        usualMode(direction: direction, tallest: tallest)
    }
    func treatment(_ part: LeafPart = .whole) -> Treatment {
        let options = options
        return Treatment(part: part, crops: mode.isStrip() ? options.cropsStrips : options.cropsPages, sharpens: options.sharpens, fullSize: options.fullSize,
                         cuts: mode.isStrip() && options.cutsGaps, findsPaper: options.backdrop == .page)
    }

    func bookmark(_ chapter: Chapter) {
        let isNew = !bookmarks.contains(chapter.id)
        let isDone = app.core.attempt { core in
            if isNew { try core.addBookmark(tracker: tracker, bookmark: Bookmark(item: item, chapter: chapter.id, name: chapter.name, addedAt: 0)) } else {
                _ = try core.removeBookmark(tracker: tracker, series: item.id, chapter: chapter.id)
            }
        } != nil
        guard isDone else { return }
        if isNew { bookmarks.insert(chapter.id) } else { bookmarks.remove(chapter.id) }
    }

    /// What stopped one page usually stopped its neighbours, so they all try again together.
    // parity: reader.retry-all
    @ObservationIgnored let failed = NSHashTable<PageView>.weakObjects()
    func loadFailedPages() { failed.allObjects.forEach { $0.load() } }

    /// In the library, which is where a score goes.
    // parity: reader.score
    var entry: LibraryEntry? { app.tracker?.id == tracker ? app.library?.entry(item.id) : nil }
    var tracking: TrackingOptions? { app.tracker?.tracking }
    func change(_ edit: (inout Tracking) -> Void) {
        guard let entry, let library = app.library else { return }
        var new = entry.tracking
        edit(&new)
        library.set([(entry.item, new)], quietly: true)
    }

    // parity: reader.cover
    func useAsCover(_ page: ReaderPage) async {
        do {
            let picture = try await store.cover(page, middle: middle(of: page))
            try app.core.setOwnPicture(tracker: tracker, series: item.id, picture: picture)
            app.coversChanged()
            if AppSettings.shared.vibrates { UINotificationFeedbackGenerator().notificationOccurred(.success) }
        } catch { error.core.tell() }
    }

    func close() {
        remember()
        opened.forEach { $0.work?.cancel() }
        isAutomatic = false
        isAsleep = false
        store.close()
        let (limit, app, tracker, series) = (Int(AppSettings.shared.pageLimit), app, tracker, item.id)
        Task {
            // Behind the last write.
            await withCheckedContinuation { done in Self.writer.async { done.resume() } }
            app.historyChanged()
            app.downloads.tidy(tracker, series)
            app.downloads.keepReady(tracker)
            await PageStore.trim(to: limit)
        }
    }

    // MARK: Taps

    /// Forward, back, or 0 for the controls. `x` and `y` go from 0 to 1.
    func step(x: Double, y: Double) -> Int {
        let (options, mode) = (options, mode)
        return Int(options.step(mode: mode, x: x, y: y))
    }
    func tap(x: Double, y: Double) {
        let step = step(x: x, y: y)
        if isAutomatic { isHeld.toggle() } else if showsControls || step == 0 { showsControls.toggle() } else { turn(step) }
    }
    // parity: reader.auto-speed
    func changeSpeed(_ step: Double) {
        touched = .now
        let options = options
        let (id, value) = mode.isStrip() ? ("scrollSpeed", min(max(options.scrollSpeed + step * 10, 20), 400)) : ("pageSeconds", min(max(options.pageSeconds - step, 2), 60))
        app.core.attempt { try $0.changeReader(series: item.id, id: id, value: .number(number: value)) }
        AppSettings.shared.reload()
    }
    /// The page in front leaves its neighbour, so all after it change partners.
    // parity: reader.shift-pairs
    func shiftPairs() {
        guard current.pages.indices.contains(page) else { return }
        let page = current.pages[page]
        if alone.remove(page) == nil { alone.insert(page) }
        pager?.reload()
    }

    func turn(_ step: Int) {
        goOn()
        pager?.turn(step)
    }
}
