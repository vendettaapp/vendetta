import Foundation
import Observation
import UIKit
import VendettaCore

/// App-wide state. Everything durable lives in the Rust core.
// parity: sources.updates
@Observable
final class AppModel {
    let core: Vendetta
    let downloads: DownloadManager
    private(set) var trackers: [Tracker] = []
    /// Where comments come from, if anywhere.
    private(set) var comments: [CommentsProvider] = []
    /// The comment providers that show on chapters.
    var chapterComments: [CommentsProvider] { comments.filter { $0.showsOnChapters == true } }
    /// The connected media servers.
    private(set) var servers: [SourceServer] = []
    /// Comics that the user has as files.
    let files: LocalFilesModel
    private var currentID: String? = UserDefaults.standard.string(forKey: Demo.key("tracker"))
    /// Goes up when a setting changes what trackers return, so that screens load again.
    private(set) var contentRevision = 0
    /// Goes up when something was read, so that screens show it.
    private(set) var historyRevision = 0
    private var libraries: [String: LibraryModel] = [:]

    var tracker: Tracker? { trackers.first { $0.id == currentID } ?? trackers.first }

    /// For what iOS starts without a screen.
    private(set) static var shared: AppModel?

    static func open() async -> Result<AppModel, Error> {
        let folder = Demo.folder
        let config = Config(dataDir: folder.path, bundledRepository: Bundle.module.url(forResource: "Trackers", withExtension: nil)?.path,
                            locale: Locale.preferredLanguages.first ?? "en", demo: Demo.isOn)
        let (device, runtime) = (Device(), ExtensionHost.shared)
        // A migration can go on for a while when the user leaves the app.
        let backgroundTime = BackgroundTime()
        defer { backgroundTime.end() }
        do {
            // Opening the library reads files, and after an update it may rewrite them.
            let core = try await Task.detached(priority: .userInitiated) {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                return try Vendetta(platform: device, config: config, runtime: runtime)
            }.value
            excludeFromBackups(folder)
            return .success(try AppModel(core))
        } catch {
            // The core knows the language, but not the one that was chosen in the library.
            Texts.reload()
            Logbook.add(.problem, .library, "The library couldn't be opened: \(error.logText)")
            return .failure(error)
        }
    }

    /// Comics and downloads can be many gigabytes, and can be had again.
    private static func excludeFromBackups(_ folder: URL) {
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        for name in ["files", "downloads"] {
            var folder = folder.appending(path: name, directoryHint: .isDirectory)
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try? folder.setResourceValues(values)
        }
    }

    private init(_ core: Vendetta) throws {
        self.core = core
        downloads = DownloadManager(core: core)
        files = LocalFilesModel(core: core)
        ExtensionImage.core = core
        AppSettings.shared.setCore(core)
        setDateWriter(writer: SystemDateWriter())
        // parity: reader.unfolded
        let screen = UIScreen.main.nativeBounds.size
        if UIDevice.current.userInterfaceIdiom == .phone, hasFoldingShape(width: screen.width, height: screen.height) { core.setCanFold() }
        try reload()
        AppLock.shared.start()
        Self.shared = self
        reloadServers()
        cacheLibraryCovers()
        if let linkBeforeStart = Self.linkBeforeStart { open(linkBeforeStart) }
        Self.linkBeforeStart = nil
    }

    /// Another library opens. What is still under way in this one must not reach that.
    func close() {
        downloads.stop()
        Self.shared = nil
    }

    private func cacheLibraryCovers() {
        let core = core
        Task { if let covers = try? await core.runInBackground({ try $0.libraryCoverUrls() }) { await ImageLoader.shared.setLibraryCovers(covers) } }
    }

    /// A series that something outside the app asked for. The library opens it.
    var requestedSeries: String?
    func show(_ series: String, of tracker: String) {
        closeOverlays()
        if let shown = self.tracker, let id = core.listedSeriesId(shown: shown.id, tracker: tracker, series: series) {
            requestedSeries = id
        } else if let other = trackers.first(where: { $0.id == tracker }) {
            select(other)
            requestedSeries = series
        }
    }

    /// How often something outside the app asked for a place in it.
    @ObservationIgnored private var externalRequestCount = 0
    /// Closes the reader and the sheets on top of the tabs.
    private func closeOverlays() {
        externalRequestCount += 1
        // The keyboard of a search field would stay, even over the reader.
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        reader?.wantsClose = true
        (activeReader, sheet, showsSettings) = (nil, nil, false)
    }

    /// Shows a series that belongs to a source, which only the built-in tracker has.
    func show(source series: String) {
        if let own = trackers.first(where: \.isBuiltIn) { show(series, of: own.id) }
    }

    /// What can be picked by holding the app's icon.
    // parity: app.shortcuts
    func updateShortcuts() async {
        guard let id = tracker?.id, let menu = try? await core.runInBackground({ core in core.logErrors { try $0.appShortcuts(tracker: id) } }), !Task.isCancelled else { return }
        UIApplication.shared.shortcutItems = menu.map { entry in
            let symbol = switch entry.kind {
            case .reading: "play.fill"
            case .library: "books.vertical"
            case .search: "magnifyingglass"
            }
            return UIApplicationShortcutItem(type: entry.link, localizedTitle: entry.title, localizedSubtitle: entry.subtitle, icon: UIApplicationShortcutIcon(systemImageName: symbol))
        }
    }
    /// The app may not have started yet.
    private static var linkBeforeStart: String?
    static func openWhenReady(_ text: String?) {
        if let text, let shared { shared.open(text) } else { linkBeforeStart = text ?? linkBeforeStart }
    }

    /// A tab that something outside the app asked for, and what to look for there.
    var requestedTab: TabContent?
    var requestedQuery: String?
    /// For links, text that was shared, widgets and what holding the app's icon offers.
    // parity: app.from-outside
    func open(_ text: String) {
        // Counts at once, so that nothing comes back that was open before.
        externalRequestCount += 1
        Task {
            await AppLock.shared.waitUntilUnlocked()
            handleLink(text)
        }
    }
    private func handleLink(_ text: String) {
        if let file = URL(string: text), file.isFileURL { return open(file: file) }
        let link: DeepLink
        do { link = try core.resolveLink(text: text, tracker: tracker?.id) } catch { return error.core.tell() }
        closeOverlays()
        switch link {
        case .series(let tracker, let series): show(series, of: tracker)
        case .continueReading(let id, let item):
            guard let tracker = trackers.first(where: { $0.id == id }) else { return }
            if tracker.id != self.tracker?.id { select(tracker) }
            readOnceClosed(item)
        case .continueLastRead:
            guard let tracker, let last = core.logErrors({ try $0.history(tracker: tracker.id, title: "", filter: .all, skip: 0, limit: 1) })?.first else { return }
            readOnceClosed(last.item)
        case .library: requestedTab = .library
        case .logServer(let address): sheet = .logServer(address)
        case .search(let query): (requestedTab, requestedQuery) = (.search, query.isEmpty ? nil : query)
        }
    }
    /// A file that was opened with the app. The backup screen reads it.
    var fileToOpen: URL?
    /// Adds comics to the local files. Everything else may be a backup, so the backup screen gets it.
    // parity: sources.files-open
    private func open(file: URL) {
        closeOverlays()
        let isComic = isComicFile(start: (try? FileHandle(forReadingFrom: file).read(upToCount: 1024)) ?? Data())
        if !isComic { fileToOpen = file }
        Task {
            await overlaysClosed()
            sheet = isComic ? .files : .backup
            if isComic { files.add([file]) }
        }
    }
    /// Nothing can open while something else is still closing: a reader that closes would take the next one with it.
    private func overlaysClosed() async {
        for _ in 0..<40 {
            // What is just being closed isn't the top anymore, but still presented by it.
            let top = UIApplication.shared.topScreen
            if reader == nil, top?.presentingViewController == nil, top?.presentedViewController == nil { return }
            try? await Task.sleep(for: .milliseconds(50))
        }
    }
    private func readOnceClosed(_ item: SeriesItem) {
        Task {
            await overlaysClosed()
            read(item)
        }
    }
    /// Opens the reader, or the page of the series if there is nothing left to read.
    func read(_ item: SeriesItem) {
        let id = tracker?.id
        Task { if await !continueReading(item) { openSeriesPage(id, item) } }
    }
    /// Does nothing if the user has switched to another tracker, which doesn't know the series.
    private func openSeriesPage(_ tracker: String?, _ item: SeriesItem) { if self.tracker?.id == tracker { requestedSeries = item.id } }

    /// Settings that a page opened, over the whole app.
    var sheet: AppSheet?
    var showsSettings = false
    /// A newer version of the app, while it is offered.
    var availableUpdate: AppRelease?
    var showsDiscordPrompt = false

    /// Extensions that have a newer version.
    private(set) var extensionUpdates = 0

    func checkExtensions() async {
        if let updates = try? await core.checkSourceUpdates() { extensionUpdates = Int(updates) }
    }
    func handleExtensionUpdates(_ extensions: [VendettaCore.Extension], at place: SourceBackend) {
        if place == defaultBackend { extensionUpdates = extensions.count { $0.isInstalled && $0.hasUpdate } }
    }

    /// Goes up when the user changed what is on a page.
    private(set) var pageRevision = 0
    func pageChanged() { pageRevision += 1 }
    func historyChanged() {
        historyRevision += 1
        // A server may have to learn about it.
        downloads.run("what was read has changed")
    }
    /// For chapters that were read or marked without a change of the library itself, also with a notification.
    func readElsewhere() {
        // Dates and chapters of volumes are counted by what was read here. Other libraries can have the same series.
        libraries.values.forEach { $0.reload() }
        historyChanged()
    }

    /// The series whose menu opened the category sheet or the question before removing it.
    var itemToCategorize: SeriesItem?
    var itemToRemove: SeriesItem?

    /// The last change, while it can still be undone.
    private(set) var pendingUndo: Undo?
    /// Where undoing is offered, the topmost last. Only that one shows it.
    var undoPlaces: [UUID] = []
    @ObservationIgnored private var undoTimeout: Task<Void, Never>?
    func offerUndo(_ step: Undo?) {
        guard let step else { return }
        commitDownloadRemovals()
        pendingUndo = step
        undoTimeout?.cancel()
        undoTimeout = Task {
            // Having it read out takes longer.
            try? await Task.sleep(for: .seconds(UIAccessibility.isVoiceOverRunning ? 20 : 6))
            if Task.isCancelled { return }
            pendingUndo = nil
            commitDownloadRemovals()
        }
        UIAccessibility.post(notification: .announcement, argument: step.label())
    }
    /// Files don't come back, so they stay until the series they belong to can't either.
    // parity: library.remove-downloads
    @ObservationIgnored private var downloadRemovals: [(tracker: String, series: String)] = []
    func removeDownloads(tracker: String, series: [String], with remove: () -> Void) {
        let before = pendingUndo
        remove()
        // They stay with a series that couldn't be removed.
        if pendingUndo !== before { downloadRemovals = series.map { (tracker, $0) } }
    }
    private func commitDownloadRemovals() {
        downloadRemovals.forEach { downloads.remove(tracker: $0.tracker, series: $0.series) }
        downloadRemovals = []
    }
    func undoLastChange() {
        guard let step = pendingUndo else { return }
        undoTimeout?.cancel()
        (pendingUndo, undoTimeout, downloadRemovals) = (nil, nil, [])
        if core.showErrors({ try $0.undo(step: step) }) != nil { reloadAfterUndo() }
    }
    func undo(_ change: RecentChange) async {
        do {
            try await core.runInBackground { [id = change.id] in try $0.undoChange(id: id) }
            reloadAfterUndo()
        } catch { error.core.tell() }
    }
    /// Goes up with every undo, so that an open reader notices one from a sheet over it.
    private(set) var undoCount = 0
    private func reloadAfterUndo() {
        undoCount += 1
        librariesChanged()
        historyChanged()
        linksChanged()
        AppSettings.shared.reload()
        guard wasHidingChanged else { return }
        (hidden, wasHidingChanged) = ([], false)
        hidingChanged()
    }

    /// Lists of series have to load again, because others are hidden now.
    func hidingChanged() { contentRevision += 1 }

    /// The series that were just hidden. The core leaves them out when the lists load again.
    private var hidden: Set<String> = []
    /// Whether a series was hidden or shown again since the lists were loaded again after an undo.
    @ObservationIgnored private var wasHidingChanged = false
    func withoutHidden(_ items: [SeriesItem]) -> [SeriesItem] { hidden.isEmpty ? items : items.filter { !hidden.contains($0.id) } }
    func hide(_ item: SeriesItem) {
        guard let tracker, let step = core.showErrors({ try $0.setSeriesIgnored(tracker: tracker.id, item: item, unwanted: true) }) else { return }
        offerUndo(step)
        hidden.insert(item.id)
        wasHidingChanged = true
        AppSettings.shared.reload()
    }
    /// Leaves it out of the row Continue Reading until it is read again.
    func setAside(_ item: SeriesItem) {
        guard let tracker else { return }
        offerUndo(core.showErrors { try $0.setSeriesAside(tracker: tracker.id, series: item.id) })
        historyChanged()
    }
    func unhide(_ item: SeriesItem) {
        guard let tracker, let step = core.showErrors({ try $0.setSeriesIgnored(tracker: tracker.id, item: item, unwanted: false) }) else { return }
        offerUndo(step)
        hidden.remove(item.id)
        wasHidingChanged = true
        AppSettings.shared.reload()
        hidingChanged()
    }

    /// For changes of the core to more than one library.
    func librariesChanged(linksNew: Bool = true) { libraries.values.forEach { $0.entriesChanged(linksNew: linksNew) } }
    /// Goes up when the user picked another cover or title.
    private(set) var coverRevision = 0
    func coversChanged() {
        coverRevision += 1
        libraries.values.forEach { $0.reload() }
        historyChanged()
    }

    // Reading without opening the page of a series first

    /// The reader, when it was opened from a list.
    var activeReader: ReaderModel?
    /// The series that is about to be read.
    private(set) var openingItem: String?
    var startError: CoreError?
    private(set) var linkRevision = 0
    @ObservationIgnored private let seriesIdsWithSources = Memoized<String, Set<String>>()

    func linksChanged() {
        linkRevision += 1
        // What waited for a source may have one now.
        downloads.run("a source was linked or changed")
    }
    func isLinked(_ series: String) -> Bool {
        guard let tracker else { return false }
        // What a source lists can be read there.
        if tracker.isBuiltIn, !isFromTracker(series: series) { return true }
        return seriesIdsWithSources.value(for: "\(tracker.id) \(linkRevision)") { Set(core.logErrors { try $0.seriesWithSources(tracker: tracker.id) } ?? []) }.contains(series)
    }
    /// Returns whether there was something left to read.
    func continueReading(_ item: SeriesItem) async -> Bool {
        guard openingItem == nil, let tracker else { return true }
        do {
            guard let next = try await findContinuation(item, nil, tracker) else { return false }
            read(item, next, tracker)
        } catch { startError = error.core }
        return true
    }
    /// Opens the chapter of a favorite page at that page.
    func open(_ page: FavoritePage) async {
        guard openingItem == nil, let tracker else { return }
        do {
            // Its series says why it can't be read.
            guard let next = try await findContinuation(page.item, page.chapter, tracker), next.chapter.id == page.chapter else { return openSeriesPage(tracker.id, page.item) }
            read(page.item, next, tracker)
            activeReader?.startPosition = ReadingPosition(page: page.page, pageCount: page.pageCount, pageOffset: page.centerY ?? 0)
        } catch { startError = error.core }
    }
    /// Whether something could open now without taking away what the user is doing.
    var isIdle: Bool { reader == nil && activeReader == nil && openingItem == nil && sheet == nil && !showsSettings && UIApplication.shared.topScreen?.presentingViewController == nil }
    private func findContinuation(_ item: SeriesItem, _ chapter: String?, _ tracker: Tracker) async throws -> ReadingContinuation? {
        openingItem = item.id
        defer { openingItem = nil }
        return try await core.continueReading(tracker: tracker.id, series: item.id, chapter: chapter, isQuick: true)
    }
    private func read(_ item: SeriesItem, _ next: ReadingContinuation, _ tracker: Tracker) {
        let reader = ReaderModel(app: self, tracker: tracker.id, item: item, isMature: next.info.mature, direction: next.info.reading, chapters: next.chapters, links: next.links, chapter: next.chapter)
        reader.isFromSeries = false
        activeReader = reader
        guard next.isStale else { return }
        reader.runWhileOpen { [core, unowned reader] in
            guard let new = try? await core.continueReading(tracker: tracker.id, series: item.id, chapter: nil, isQuick: false), !Task.isCancelled else { return }
            reader.updateChapters(new.chapters)
        }
    }

    /// The open reader, no matter which screen opened it.
    @ObservationIgnored weak var reader: ReaderModel?
    /// iOS may close the app before the user comes back to it.
    // parity: reader.comes-back
    func saveOpenChapter() {
        // What was open is still waiting behind the lock.
        if isRestoringChapter { return }
        let open = reader.flatMap { $0.isPrivate ? nil : InterruptedChapter(tracker: $0.tracker, item: $0.item, chapter: $0.current.id) }
        // Behind the page it is at.
        let (core, downloads) = (core, downloads)
        ReaderModel.writeQueue.async {
            core.logErrors { try $0.saveOpenChapter(chapter: open) }
            // The user may go on reading on another device.
            if open != nil { Task { @MainActor in downloads.run("the app was left while reading") } }
        }
        // New ones move there when they show the next time.
        cacheLibraryCovers()
    }
    @ObservationIgnored private var isRestoringChapter = true
    /// Back to the chapter that was open, unless something else was asked for meanwhile.
    func restoreOpenChapter() async {
        await AppLock.shared.waitUntilUnlocked()
        isRestoringChapter = false
        guard let open = core.logErrors({ try $0.takeOpenChapter() }), externalRequestCount == 0, reader == nil, let tracker = trackers.first(where: { $0.id == open.tracker }) else { return }
        if tracker.id != self.tracker?.id { select(tracker) }
        // The page of the series says why it can't be read right now.
        let next = try? await findContinuation(open.item, open.chapter, tracker)
        guard externalRequestCount == 0, reader == nil else { return }
        if let next { read(open.item, next, tracker) } else { openSeriesPage(tracker.id, open.item) }
    }

    func reload() throws {
        TrackerIconCache.clearCache()
        trackers = try core.trackers()
        downloads.refresh()
        comments = core.logErrors { try $0.commentsProviders() } ?? []
        libraries = Dictionary(uniqueKeysWithValues: trackers.filter { $0.tracking != nil }.map { tracker in
            (tracker.id, libraries[tracker.id] ?? LibraryModel(tracker: tracker.id, app: self))
        })
    }
    /// Marks a tracker as signed out. Returns whether an account was signed in until now.
    func handleExpiredLogin(_ id: String) -> Bool {
        let wasSignedIn = trackers.contains { $0.id == id && $0.account != nil }
        core.logErrors { _ in try reload() }
        return wasSignedIn
    }

    /// Where extensions run unless the user set up something else.
    var defaultBackend: SourceBackend { core.defaultSourceBackend() }
    /// Some versions of the app only read from elsewhere.
    var canRunExtensions: Bool { defaultBackend == .device }

    /// Connects a media server. With `id`, the server with that id is changed instead.
    func connect(_ entry: ServerInput, id: String?) async throws {
        do { _ = try await core.connectServer(entry: entry, id: id) } catch CoreError.Source(.localNetworkDenied, let at, let reason) {
            // The first time, iOS fails and only then asks. A user who agrees shouldn't have to press again.
            try await Task.sleep(for: .seconds(1))
            guard UIApplication.shared.applicationState != .active else { throw CoreError.Source(fault: .localNetworkDenied, failedSource: at, reason: reason) }
            while UIApplication.shared.applicationState != .active { try await Task.sleep(for: .seconds(0.3)) }
            _ = try await core.connectServer(entry: entry, id: id)
        }
        reloadServers()
        downloads.run("a server was connected")
    }
    func disconnect(_ id: String) throws {
        try core.disconnectServer(id: id)
        reloadServers()
    }
    private func reloadServers() { servers = core.logErrors { try $0.servers() } ?? [] }

    func select(_ tracker: Tracker) {
        currentID = tracker.id
        UserDefaults.standard.set(tracker.id, forKey: Demo.key("tracker"))
        // Changes on one tracker can reach the others.
        libraries[tracker.id]?.reload()
    }

    /// Selects a tracker from a menu above the page: the menu closes first, then one tracker fades into the other.
    func crossfade(to tracker: Tracker) {
        Task {
            try? await Task.sleep(for: .milliseconds(250))
            let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
            guard let window, let old = window.snapshotView(afterScreenUpdates: false) else { return select(tracker) }
            window.addSubview(old)
            select(tracker)
            // The new tracker's screen needs a moment to appear.
            UIView.animate(withDuration: 0.3, delay: 0.1) { old.alpha = 0 } completion: { _ in old.removeFromSuperview() }
        }
    }

    /// The library of the current tracker, if it has one.
    var library: LibraryModel? { tracker.flatMap(library(of:)) }
    func library(of tracker: Tracker) -> LibraryModel? { libraries[tracker.id] }

    func signIn(_ tracker: Tracker) async throws {
        _ = try await core.login(tracker: tracker.id)
        try await signedIn(tracker)
    }
    /// For trackers that ask for a password or a token here.
    func signIn(_ tracker: Tracker, name: String, secret: String) async throws {
        _ = try await core.loginWithCredentials(tracker: tracker.id, name: name, secret: secret)
        try await signedIn(tracker)
    }
    private func signedIn(_ tracker: Tracker) async throws {
        try reload()
        await libraries[tracker.id]?.refresh(force: true)
    }

    func signOut(_ tracker: Tracker) async throws {
        try await core.logout(tracker: tracker.id)
        try reload()
        libraries[tracker.id]?.reload()
    }

    func install(_ available: AvailableTracker) async throws {
        let tracker = try await core.installTracker(id: available.id, repository: available.repository)
        try reload()
        select(tracker)
        (sheet, showsSettings) = (nil, false)
    }

    /// Series and chapters then have other comments, or none.
    func updateCommentSettings(_ change: (Vendetta) async throws -> Void) async throws {
        try await change(core)
        TrackerIconCache.clearCache()
        comments = core.logErrors { try $0.commentsProviders() } ?? []
        contentRevision += 1
    }

    /// Asks repositories for new tracker versions, at most once a day unless forced.
    func updateTrackers(force: Bool) async throws {
        guard try await !core.updateTrackers(force: force).isEmpty else { return }
        try reload()
        contentRevision += 1
    }

    func remove(_ id: String) async throws {
        try await core.removeTracker(id: id)
        try reload()
    }

    /// Restores a backup and reloads everything, because all of it may have changed. Without `parts`, all of them are restored.
    func restore(_ backup: Data, parts: [BackupPart]? = nil) async throws -> [String] {
        let failed = try await core.restoreBackup(data: backup, parts: parts)
        AppSettings.shared.reload()
        try reloadEverything()
        linksChanged()
        return failed
    }
    /// Reloads everything that shows titles or texts of the core.
    private func reloadEverything() throws {
        try reload()
        libraries.values.forEach { $0.reload() }
        contentRevision += 1
        historyChanged()
    }

    func finishImport(_ file: ImportFile, _ picks: [ImportPick], into tracker: String) async throws -> ImportReport {
        let report = try await core.runInBackground { try $0.finishImport(tracker: tracker, file: file, picks: picks) }
        libraries[tracker]?.entriesChanged()
        historyChanged()
        linksChanged()
        return report
    }

    /// What the core changed may show in more than the settings.
    // parity: trackers.settings
    func applySettingChange(_ effect: SettingChangeEffect) throws {
        switch effect {
        case .nothing: break
        case .trackers: try reload()
        case .pages: contentRevision += 1
        case .everything: try reloadEverything()
        case .language:
            try reloadEverything()
            if let tracker, tracker.account != nil { Task { [library] in await library?.refresh() } }
        case .history: historyChanged()
        case .demo: OpenLibrary.shared.switchDemo()
        }
    }

    @ObservationIgnored private let cachedMatureContent = Memoized<Int, Bool>()
    var matureContent: Bool { cachedMatureContent.value(for: contentRevision) { core.logErrors { try $0.allowsMatureContent() } ?? false } }
}
