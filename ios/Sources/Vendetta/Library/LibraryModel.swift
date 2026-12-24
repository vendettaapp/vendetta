import Foundation
import Observation
import VendettaCore

/// One tracker's library: the device's copy, kept in step with the site.
// parity: library.offline-edits
@Observable
final class LibraryModel {
    private(set) var entries: [String: LibraryEntry] = [:]
    /// The user's own, in their order. Trackers don't know about them.
    private(set) var categories: [SeriesCategory] = []
    private(set) var isSyncing = false
    /// Goes up when entries or categories change.
    private(set) var changes = 0
    @ObservationIgnored private var rails: [LibraryRailKind: Remembered<Int, [SeriesItem]>] = [:]
    /// The last edit or download that the tracker refused.
    var error: CoreError?
    private var fetched: Date?

    private let tracker: String
    private let core: Vendetta
    /// Returns whether anyone was signed in until now.
    private let loginEnded: () -> Bool

    init(tracker: String, core: Vendetta, loginEnded: @escaping () -> Bool) {
        self.tracker = tracker
        self.core = core
        self.loginEnded = loginEnded
        reload()
    }

    /// By the id it has in one place, of a series that may be shown from another.
    @ObservationIgnored private var others: [String: String] = [:]
    func entry(_ id: String) -> LibraryEntry? { entries[id] ?? others[id].flatMap { entries[$0] } }

    var waiting: Int { entries.values.count { $0.pending } }

    /// What a `libraryRail` shows, each with a line about its progress.
    func rail(_ kind: LibraryRailKind) -> [SeriesItem] {
        rails[kind, default: Remembered()].value(for: changes) { (try? core.libraryRail(tracker: tracker, kind: kind)) ?? [] }
    }

    func reload() {
        let found = (try? core.library(tracker: tracker)) ?? []
        entries = Dictionary(found.map { ($0.item.id, $0) }) { a, _ in a }
        others = Dictionary(found.flatMap { entry in entry.also.map { ($0, entry.item.id) } }) { a, _ in a }
        reloadCategories()
    }
    private func reloadCategories() {
        categories = (try? core.categories(tracker: tracker)) ?? []
        changes += 1
    }

    func addCategory(_ name: String) { arrange { try core.addCategory(tracker: tracker, name: name) } }
    func renameCategory(_ name: String, to new: String) { arrange { try core.renameCategory(tracker: tracker, name: name, to: new) } }
    func removeCategory(_ name: String) { arrange { AppModel.shared?.offer(try core.removeCategory(tracker: tracker, name: name)) } }
    func setRule(_ rule: CategoryRule, of name: String) { arrange { try core.setCategoryRule(tracker: tracker, name: name, rule: rule) } }
    func arrangeCategories(_ names: [String]) { arrange { try core.arrangeCategories(tracker: tracker, names: names) } }
    func categorize(_ series: [String], _ category: String, member: Bool) {
        arrange { try core.categorize(tracker: tracker, category: category, series: series, member: member) }
    }
    private func arrange(_ work: () throws -> Void) {
        do { try work() } catch { self.error = error.core }
        reloadCategories()
    }

    /// Shows the change at once and sends it in the background.
    func set(_ tracking: Tracking?, for item: SeriesItem) { set([(item, tracking)]) }
    /// `quietly` without offering to take it back, such as in the reader, which covers the offer.
    func set(_ changes: [(item: SeriesItem, tracking: Tracking?)], quietly: Bool = false) {
        do {
            let step = try core.changeTracking(tracker: tracker, changes: changes.map { TrackingChange(item: entry($0.item.id)?.item ?? $0.item, tracking: $0.tracking) })
            if !quietly { AppModel.shared?.offer(step) }
        } catch {
            self.error = error.core
        }
        reload()
        Task { await sync(fetch: false, quiet: true) }
    }

    func readUpTo(_ chapter: Chapter, of item: SeriesItem) {
        do { try core.readUpTo(tracker: tracker, item: item, chapter: chapter) } catch { self.error = error.core }
        reload()
        Task { await sync(fetch: false, quiet: true) }
    }

    /// The core changed many at once.
    func edited() {
        reload()
        Task { await sync(fetch: false, quiet: true) }
    }

    /// Downloads the library unless that was a moment ago.
    func refresh(force: Bool = false) async {
        if !force, let fetched, fetched.timeIntervalSinceNow > -300 { return }
        // Not tied to the view that asked, so leaving a screen doesn't stop it halfway.
        await Task { await sync(fetch: true, quiet: !force) }.value
    }

    private func sync(fetch: Bool, quiet: Bool) async {
        if fetch { isSyncing = true }
        defer { if fetch { isSyncing = false } }
        do {
            try await core.sync(tracker: tracker, fetch: fetch)
            if fetch { fetched = .now }
        } catch {
            switch error.core {
            case .LoginRequired:
                if loginEnded() { self.error = .LoginRequired }
            // Edits simply wait for a connection.
            case .Network, .RateLimited: if !quiet { self.error = error.core }
            case let other: self.error = other
            }
        }
        reload()
        // There may be chapters out that should be here already.
        if fetch { AppModel.shared?.downloads.keepReady(tracker) }
    }
}

extension LibraryEntry: Identifiable {
    public var id: String { item.id }
}
