import Foundation
import Observation
import UIKit
import VendettaCore

/// App-wide state. Everything durable lives in the Rust core.
// parity: sources.updates
@Observable
final class AppModel {
    let core: Vendetta
    let downloads: Downloads
    private(set) var trackers: [Tracker] = []
    /// Where comments come from, if anywhere.
    private(set) var comments: [CommentsProvider] = []
    /// The ones that show on chapters.
    var chapterComments: [CommentsProvider] { comments.filter { $0.onChapters == true } }
    /// The servers that are set up.
    private(set) var servers: [SourcePlace: SourceServer] = [:]
    /// Comics that the reader has as files.
    let files: FilesModel
    private var currentID: String? = UserDefaults.standard.string(forKey: "tracker")
    /// Goes up when a setting changes what trackers return, so that screens load again.
    private(set) var generation = 0
    /// Goes up when something was read, so that screens show it.
    private(set) var readings = 0
    private var libraries: [String: LibraryModel] = [:]

    var tracker: Tracker? { trackers.first { $0.id == currentID } ?? trackers.first }

    /// For what iOS starts without a screen.
    private(set) static var shared: AppModel?

    /// Whoever needs the app first starts it: its window, or iOS for something in the background. The others get the same one.
    private static let starting = Task { await open() }
    static func start() async -> Result<AppModel, Error> { await starting.value }

    private static func open() async -> Result<AppModel, Error> {
        let folder = URL.applicationSupportDirectory.appending(path: "Vendetta")
        let config = Config(dataDir: folder.path, bundledRepository: Bundle.module.url(forResource: "Trackers", withExtension: nil)?.path,
                            locale: Locale.preferredLanguages.first ?? "en")
        let (device, runtime) = (Device(), ExtensionHost.shared)
        do {
            // Opening the library reads files, and after an update it may rewrite them.
            let core = try await Task.detached(priority: .userInitiated) {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                return try Vendetta(platform: device, config: config, runtime: runtime)
            }.value
            keepOutOfBackups(folder)
            return .success(try AppModel(core))
        } catch { return .failure(error) }
    }

    /// Comics and downloads can be many gigabytes, and can be had again.
    private static func keepOutOfBackups(_ folder: URL) {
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
        downloads = Downloads(core: core)
        files = FilesModel(core: core)
        ExtensionImage.core = core
        AppSettings.shared.attach(core)
        try reload()
        reloadSources()
        Self.shared = self
        (shortcut, Self.early) = (Self.early, nil)
    }

    /// A series that something outside the app asked for. The library opens it.
    var asked: String?
    func show(_ series: String, of tracker: String) {
        (reading, sheet, showsSettings) = (nil, nil, false)
        if let shown = self.tracker, let id = core.listedSeries(shown: shown.id, tracker: tracker, series: series) {
            asked = id
        } else if let other = trackers.first(where: { $0.id == tracker }) {
            select(other)
            asked = series
        }
    }

    /// One that a source has.
    func show(source series: String) {
        if let own = trackers.first(where: \.isBuiltIn) { show(series, of: own.id) }
    }

    /// What can be picked by holding the app's icon.
    enum Shortcut: String, CaseIterable {
        case resume, library, search
        private var item: UIApplicationShortcutItem {
            let (title, symbol) = switch self {
            case .resume: (T.lists.continueReading, "play.fill")
            case .library: (T.library.library, "books.vertical")
            case .search: (T.search.search, "magnifyingglass")
            }
            return UIApplicationShortcutItem(type: rawValue, localizedTitle: title, localizedSubtitle: nil, icon: UIApplicationShortcutIcon(systemImageName: symbol))
        }
        static func offer() { UIApplication.shared.shortcutItems = allCases.map(\.item) }
    }
    var shortcut: Shortcut?
    /// The app may not have started yet.
    private static var early: Shortcut?
    static func asks(_ item: UIApplicationShortcutItem?) {
        guard let picked = item.flatMap({ Shortcut(rawValue: $0.type) }) else { return }
        if let shared { (shared.reading, shared.sheet, shared.showsSettings, shared.shortcut) = (nil, nil, false, picked) } else { early = picked }
    }

    /// Settings that a page opened, over the whole app.
    var sheet: AppSheet?
    var showsSettings = false

    /// Extensions that have a newer version.
    private(set) var extensionUpdates = 0

    func checkExtensions() async {
        if let updates = try? await core.checkSourceUpdates() { extensionUpdates = Int(updates) }
    }
    func found(_ extensions: [VendettaCore.Extension], at place: SourcePlace) {
        if place == defaultPlace { extensionUpdates = extensions.count { $0.installed && $0.hasUpdate } }
    }

    /// Goes up when the reader changed what is on a page.
    private(set) var pageChanges = 0
    func pageChanged() { pageChanges += 1 }
    func historyChanged() { readings += 1 }

    /// What a menu of a series asks for, over everything else.
    var categorizing: SeriesItem?
    var removing: SeriesItem?

    /// The last change, while it can still be taken back.
    private(set) var undoable: Undo?
    @ObservationIgnored private var forgetting: Task<Void, Never>?
    func offer(_ step: Undo?) {
        guard let step else { return }
        undoable = step
        forgetting?.cancel()
        forgetting = Task {
            // Whoever has it read out needs longer.
            try? await Task.sleep(for: .seconds(UIAccessibility.isVoiceOverRunning ? 20 : 6))
            if !Task.isCancelled { undoable = nil }
        }
        UIAccessibility.post(notification: .announcement, argument: step.label())
    }
    func takeBack() {
        guard let step = undoable else { return }
        (undoable, forgetting) = (nil, nil)
        guard core.attempt({ try $0.undo(step: step) }) != nil else { return }
        librariesEdited()
        historyChanged()
        AppSettings.shared.reload()
        if !hidden.isEmpty {
            hidden = []
            hidingChanged()
        }
    }

    /// Lists of series have to load again, because others are hidden now.
    func hidingChanged() { generation += 1 }

    /// What was hidden just now. The core leaves it out from the next time on.
    private var hidden: Set<String> = []
    func wanted(_ items: [SeriesItem]) -> [SeriesItem] { hidden.isEmpty ? items : items.filter { !hidden.contains($0.id) } }
    func hide(_ item: SeriesItem) {
        guard let tracker, let step = core.attempt({ try $0.setUnwanted(tracker: tracker.id, item: item, unwanted: true) }) else { return }
        offer(step)
        hidden.insert(item.id)
        AppSettings.shared.reload()
    }
    func showAgain(_ item: SeriesItem) {
        guard let tracker, core.attempt({ try $0.setUnwanted(tracker: tracker.id, item: item, unwanted: false) }) != nil else { return }
        hidden.remove(item.id)
        AppSettings.shared.reload()
        hidingChanged()
    }

    /// The core changed more than one of them.
    func librariesEdited() { libraries.values.forEach { $0.edited() } }
    /// Goes up when the reader picked another cover or title.
    private(set) var covers = 0
    func coversChanged() {
        covers += 1
        libraries.values.forEach { $0.reload() }
        historyChanged()
    }

    // Reading without opening the page of a series first

    /// The reader, when it was opened from a list.
    var reading: ReaderModel?
    /// The series that is about to be read.
    private(set) var starting: String?
    var startError: CoreError?
    private var links = 0
    @ObservationIgnored private let linked = Remembered<String, Set<String>>()

    func linksChanged() { links += 1 }
    func isLinked(_ series: String) -> Bool {
        guard let tracker else { return false }
        // What a source lists can be read there.
        if tracker.isBuiltIn, !series.hasPrefix("@") { return true }
        return linked.value(for: "\(tracker.id) \(links)") { Set((try? core.linkedSeries(tracker: tracker.id)) ?? []) }.contains(series)
    }
    /// Returns whether there was something left to read.
    func continueReading(_ item: SeriesItem) async -> Bool {
        guard starting == nil, let tracker else { return true }
        starting = item.id
        defer { starting = nil }
        do {
            guard let next = try await core.continueReading(tracker: tracker.id, series: item.id) else { return false }
            reading = ReaderModel(app: self, tracker: tracker.id, item: item, isMature: next.info.mature, direction: next.info.reading, chapters: next.chapters, links: next.links, chapter: next.chapter)
        } catch { startError = error.core }
        return true
    }

    func reload() throws {
        IconFiles.forget()
        trackers = try core.trackers()
        downloads.changed()
        comments = (try? core.commentsProviders()) ?? []
        libraries = Dictionary(uniqueKeysWithValues: trackers.filter { $0.tracking != nil }.map { tracker in
            (tracker.id, libraries[tracker.id] ?? LibraryModel(tracker: tracker.id, core: core) { [weak self] in
                let ended = self?.trackers.first { $0.id == tracker.id }?.account != nil
                try? self?.reload()
                return ended
            })
        })
    }

    /// Where extensions run unless the reader set up something else.
    var defaultPlace: SourcePlace { core.defaultSourcePlace() }
    /// Some versions of the app only read from elsewhere.
    var runsSources: Bool { defaultPlace == .device }

    func connect(_ place: SourcePlace, address: String, user: String, password: String) async throws {
        _ = try await core.connectSourceServer(place: place, address: address, user: user, password: password)
        reloadSources()
    }
    func disconnect(_ place: SourcePlace) throws {
        try core.disconnectSourceServer(place: place)
        reloadSources()
    }
    private func reloadSources() {
        for place in [SourcePlace.server, .komga] { servers[place] = try? core.sourceServer(place: place) }
        SourceAccess.logins = (try? core.sourceLogins()) ?? []
    }

    func select(_ tracker: Tracker) {
        currentID = tracker.id
        UserDefaults.standard.set(tracker.id, forKey: "tracker")
        // Changes on one tracker can reach the others.
        libraries[tracker.id]?.reload()
    }

    /// The same from a menu above the page: that closes first, and then one tracker fades into the other.
    func fade(to tracker: Tracker) {
        Task {
            try? await Task.sleep(for: .milliseconds(250))
            let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
            guard let window, let old = window.snapshotView(afterScreenUpdates: false) else { return select(tracker) }
            window.addSubview(old)
            select(tracker)
            // The new one needs a moment to be there.
            UIView.animate(withDuration: 0.3, delay: 0.1) { old.alpha = 0 } completion: { _ in old.removeFromSuperview() }
        }
    }

    /// The current tracker's, if it keeps one.
    var library: LibraryModel? { tracker.flatMap(library(of:)) }
    func library(of tracker: Tracker) -> LibraryModel? { libraries[tracker.id] }

    func signIn(_ tracker: Tracker) async throws {
        _ = try await core.login(tracker: tracker.id)
        try await signedIn(tracker)
    }
    /// For trackers that ask for a password or a token here.
    func signIn(_ tracker: Tracker, name: String, secret: String) async throws {
        _ = try await core.loginWith(tracker: tracker.id, name: name, secret: secret)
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
    func changeComments(_ change: (Vendetta) async throws -> Void) async throws {
        try await change(core)
        IconFiles.forget()
        comments = (try? core.commentsProviders()) ?? []
        generation += 1
    }

    /// Asks repositories for new tracker versions, at most once a day unless forced.
    func updateTrackers(force: Bool) async throws {
        guard try await !core.updateTrackers(force: force).isEmpty else { return }
        try reload()
        generation += 1
    }

    func remove(_ id: String) async throws {
        try await core.removeTracker(id: id)
        try reload()
    }

    /// Everything may be different now.
    func restore(_ backup: Data) async throws -> [String] {
        let failed = try await core.restoreBackup(data: backup)
        try reload()
        libraries.values.forEach { $0.reload() }
        AppSettings.shared.reload()
        generation += 1
        historyChanged()
        linksChanged()
        return failed
    }

    func finishImport(_ file: ImportFile, _ picks: [ImportPick], into tracker: String) async throws -> ImportReport {
        let report = try await core.away { core in
            // A way back.
            _ = try core.keepBackup()
            return try core.finishImport(tracker: tracker, file: file, picks: picks)
        }
        libraries[tracker]?.edited()
        historyChanged()
        linksChanged()
        return report
    }

    /// What the core changed may show in more than the settings.
    // parity: trackers.settings
    func changed(_ effect: SettingEffect) throws {
        if [.trackers, .everything].contains(effect) { try reload() }
        if [.pages, .everything].contains(effect) { generation += 1 }
        if effect == .history { historyChanged() }
    }

    @ObservationIgnored private let mature = Remembered<Int, Bool>()
    var matureContent: Bool { mature.value(for: generation) { (try? core.matureContent()) ?? false } }
}
