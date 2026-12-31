import Foundation
import Observation
import VendettaCore

/// One tracker's library: the device's copy, kept in step with the site.
// parity: library.offline-edits
@Observable
final class LibraryModel {
    private(set) var entries: [String: LibraryEntry] = [:] { didSet { entriesVersion += 1 } }
    /// Goes up with every change of the entries, which are too many to compare.
    @ObservationIgnored private(set) var entriesVersion = 0
    /// The categories that the user has created, in their order. Trackers don't know about them.
    private(set) var categories: [SeriesCategory] = []
    /// What the tracker doesn't have in the library anymore, although something was done with it here.
    private(set) var removedSeries: [LibraryEntry] = []
    /// What the sources didn't answer for when they were last asked.
    private(set) var refreshProblems: [RefreshProblem] = []
    /// How many syncs are running, because there can be more than one.
    private var activeSyncCount = 0
    var isSyncing: Bool { activeSyncCount > 0 }
    /// Goes up when entries or categories change.
    private(set) var revision = 0
    /// Goes up when the user changes entries by hand.
    private(set) var userEditCount: UInt32 = 0
    /// The core tells by it when it may put series that were edited in order.
    func startVisit() -> UInt32 {
        visitNumber += 1
        return visitNumber
    }
    @ObservationIgnored private var visitNumber: UInt32 = 0
    private var rails: [LibraryRailKind: [SeriesItem]] = [:]
    /// False until the library was read. Before that, it isn't known whether it is empty.
    private(set) var isLoaded = false
    /// Why the device's copy can't be read. What was read of it before stays.
    private(set) var loadError: CoreError?
    /// The last edit or download that the tracker refused.
    var actionError: CoreError?

    let tracker: String
    private let core: Vendetta
    /// The one this library belongs to, which isn't the open one anymore after the demo was switched.
    @ObservationIgnored private weak var app: AppModel?

    init(tracker: String, app: AppModel) {
        self.tracker = tracker
        self.app = app
        core = app.core
        reload()
    }

    /// By the id it has in one place, of a series that may be shown from another.
    @ObservationIgnored private var primaryIds: [String: String] = [:]
    func entry(_ id: String) -> LibraryEntry? { entries[id] ?? primaryIds[id].flatMap { entries[$0] } }

    /// How many changes the tracker doesn't have yet.
    private(set) var pendingChangeCount = 0

    /// Of many changes, how far they have been sent.
    private(set) var sendProgress: SendProgress?
    /// Counts down while changes are sent. The entries themselves don't have to be loaded for it.
    func watchPendingChanges() async {
        while true {
            let found = try? await core.runInBackground { [tracker] in (try $0.pendingChanges(tracker: tracker).count, try $0.sendProgress(tracker: tracker)) }
            guard let found, !Task.isCancelled else { return }
            (pendingChangeCount, sendProgress) = found
            guard pendingChangeCount > 0, (try? await Task.sleep(for: .seconds(3))) != nil else { return }
        }
    }

    /// What a `libraryRail` shows, each with a line about its progress.
    func rail(_ kind: LibraryRailKind) -> [SeriesItem] { rails[kind] ?? [] }

    func reload() { Task { await loadEntries() } }
    @ObservationIgnored private var loadNumber = 0
    /// Loads the entries on a background thread. The old ones show until then, and only the last call counts.
    private func loadEntries() async {
        loadNumber += 1
        let mine = loadNumber
        var failed: CoreError?
        do {
            let (found, rails, removed, pending, problems) = try await core.runInBackground { [tracker] core in
                let found = Entries(try core.library(tracker: tracker))
                var rails: [LibraryRailKind: [SeriesItem]] = [:]
                for kind in LibraryRailKind.allCases { rails[kind] = try core.libraryRail(tracker: tracker, kind: kind) }
                return (found, rails, try core.removedSeries(tracker: tracker), try core.pendingChanges(tracker: tracker).count,
                        try core.refreshProblems(tracker: tracker))
            }
            if mine == loadNumber {
                (removedSeries, pendingChangeCount, refreshProblems) = (removed, pending, problems)
                show(found, rails)
            }
        } catch { failed = error.core }
        guard mine == loadNumber else { return }
        failed?.log()
        (loadError, isLoaded) = (failed, true)
    }
    private func show(_ found: Entries, _ rails: [LibraryRailKind: [SeriesItem]]) {
        self.rails = rails
        (entries, primaryIds) = (found.byId, found.primaryIds)
        reloadCategories()
    }
    private func reloadCategories() {
        if let now = core.logErrors({ try $0.categories(tracker: tracker) }) { categories = now }
        revision += 1
    }

    // These two say so on top of the open sheet if the name is used.
    func addCategory(_ name: String) {
        core.showErrors { try $0.addCategory(tracker: tracker, name: name) }
        categoriesChanged()
    }
    func renameCategory(_ name: String, to new: String) -> Bool {
        defer { categoriesChanged() }
        return core.showErrors { try $0.renameCategory(tracker: tracker, name: name, to: new) } != nil
    }
    func removeCategory(_ name: String) { editCategories { app?.offerUndo(try core.removeCategory(tracker: tracker, name: name)) } }
    func setRule(_ rule: CategoryRule, of name: String) { editCategories { try core.setCategoryRule(tracker: tracker, name: name, rule: rule) } }
    func changeCategory(_ name: String, id: String, value: FormValue) {
        editCategories { try core.changeCategory(tracker: tracker, name: name, id: id, value: value) }
        app?.downloads.queueAutoDownloads(tracker)
    }
    func reorderCategories(_ names: [String]) { editCategories { try core.reorderCategories(tracker: tracker, names: names) } }
    func setCategoryMembership(_ series: [String], _ category: String, member: Bool) {
        editCategories { try core.setCategoryMembership(tracker: tracker, category: category, series: series, member: member) }
    }
    // parity: library.pin, library.own-order
    func isPinned(_ series: String) -> Bool { (try? core.seriesOptions(tracker: tracker, series: series))?.isPinned == true }
    func setPinned(_ series: String, _ isPinned: Bool) { editCategories { try core.setSeriesPinned(tracker: tracker, series: series, isPinned: isPinned) } }
    func reorderSeries(_ series: [String]) { editCategories { try core.reorderLibrary(tracker: tracker, series: series) } }
    /// Puts removed series into the library again, or never asks about them again.
    func resolveRemovedSeries(_ series: [String], restores: Bool) async {
        do {
            app?.offerUndo(try await core.runInBackground { [tracker] in try $0.resolveRemovedSeries(tracker: tracker, series: series, bringsBack: restores) })
            removedSeries.removeAll { series.contains($0.item.id) }
        } catch { actionError = error.core }
        entriesChanged()
    }
    private func editCategories(_ work: () throws -> Void) {
        do { try work() } catch { actionError = error.core }
        categoriesChanged()
    }
    private func categoriesChanged() {
        // Filters and the place of new series go by their names.
        AppSettings.shared.reload()
        reloadCategories()
    }

    /// Shows the change at once and sends it in the background.
    func set(_ tracking: Tracking?, for item: SeriesItem) {
        let isNew = tracking != nil && entry(item.id) == nil
        set([(item, tracking)])
        // parity: library.new-category
        if isNew, core.logErrors({ try $0.shouldAskForCategory(tracker: tracker) }) == true { app?.itemToCategorize = item }
    }
    func set(_ changes: [(item: SeriesItem, tracking: Tracking?)]) {
        do {
            app?.offerUndo(try core.changeTracking(tracker: tracker, changes: changes.map { TrackingChange(item: entry($0.item.id)?.item ?? $0.item, tracking: $0.tracking) }))
            userEditCount += 1
            show(changes)
        } catch {
            actionError = error.core
        }
        entriesChanged()
    }

    /// Changed at once, in case the user taps again before the core's copy is read.
    private func show(_ changes: [(item: SeriesItem, tracking: Tracking?)]) {
        var now = entries
        for (item, tracking) in changes {
            guard let id = entry(item.id)?.item.id else { continue }
            if let tracking { now[id]?.tracking = tracking } else { now[id] = nil }
        }
        entries = now
    }

    func readUpTo(_ chapter: Chapter, of item: SeriesItem) {
        do { try core.markReadUpTo(tracker: tracker, item: item, chapter: chapter) } catch { actionError = error.core }
        entriesChanged()
        app?.historyChanged()
    }

    /// After the core changed entries. Without `linksNew`, series that are only here stay so for now.
    func entriesChanged(linksNew: Bool = true) {
        reload()
        Task { await sync(fetch: false, quiet: true, linksNew: linksNew) }
    }

    /// Downloads the library unless that was a moment ago.
    func refresh(force: Bool = false) async {
        if !force, core.isLibraryFresh(tracker: tracker) { return }
        // Not tied to the view that asked, so leaving a screen doesn't stop it halfway.
        await Task { await sync(fetch: true, quiet: !force) }.value
    }

    // parity: trackers.link-new
    private func linkNewSeries() async {
        guard (try? await core.linkNewSeries(tracker: tracker)) == true else { return }
        // A few at a time, so this is no reason to look for more.
        app?.librariesChanged(linksNew: false)
        app?.linksChanged()
    }
    private func sync(fetch: Bool, quiet: Bool, linksNew: Bool = true) async {
        if fetch { activeSyncCount += 1 }
        defer { if fetch { activeSyncCount -= 1 } }
        do {
            try await core.sync(tracker: tracker, fetch: fetch)
            if linksNew { Task { await linkNewSeries() } }
        } catch {
            let problem = error.core
            if problem == .LoginRequired {
                if app?.handleExpiredLogin(tracker) == true { actionError = problem }
            } else if !quiet || !describeError(error: problem).isTemporary {
                // Edits simply wait.
                actionError = problem
            }
        }
        await loadEntries()
        // Also after an error: there may be chapters out that should be here already.
        if fetch { app?.downloads.queueAutoDownloads(tracker) }
    }
}

/// Made in the background, because it takes a while for thousands of series.
private nonisolated struct Entries: Sendable {
    let byId: [String: LibraryEntry]
    let primaryIds: [String: String]

    init(_ found: [LibraryEntry]) {
        byId = Dictionary(found.map { ($0.item.id, $0) }) { a, _ in a }
        primaryIds = Dictionary(found.flatMap { entry in entry.otherIds.map { ($0, entry.item.id) } }) { a, _ in a }
    }
}

extension LibraryEntry: Identifiable {
    public var id: String { item.id }
}
