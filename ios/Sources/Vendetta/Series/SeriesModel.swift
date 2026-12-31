import Foundation
import Observation
import VendettaCore

@Observable
final class SeriesModel {
    private let tracker: Tracker
    let id: String
    let preview: SeriesItem?
    @ObservationIgnored private let app: AppModel
    private(set) var info: SeriesInfo?
    /// The series as the library would store it.
    private(set) var item: SeriesItem?
    private let shown = PageModel()
    var page: Page? { shown.page }
    var sections: [SectionModel] { shown.sections }
    private(set) var error: CoreError?
    var tab = ""
    let sources: SourceLinks
    private(set) var chapters: ChapterListModel?
    /// Where else it could be tracked.
    private(set) var linkedTrackers: [OtherTracker] = []
    /// Trackers that lost it, until the user decided about it.
    private(set) var goneFrom: [GoneSeries] = []
    private(set) var options = SeriesOptions(isPrivate: false, isMuted: false, autoDownload: .default)

    /// Views make these all the time and mostly throw them away, so nothing is asked for yet.
    init(tracker: Tracker, id: String, preview: SeriesItem?, app: AppModel) {
        (self.tracker, self.id, self.preview, self.app) = (tracker, id, preview, app)
        sources = SourceLinks(tracker: tracker.id, series: id, app: app)
    }

    /// What the library and everything else on this device calls it. An address can have another name for it.
    var key: String { info?.id ?? id }

    func load() async {
        if page == nil, let cached = app.core.cachedSeries(tracker: tracker.id, id: id) {
            show(cached.value)
            if cached.isFresh { return }
        }
        do {
            show(try await app.core.fetchSeries(tracker: tracker.id, id: id))
            error = nil
        } catch {
            if !error.isCancellation, page == nil { self.error = error.core }
        }
    }
    func markVisited() { app.core.logErrors { try $0.markSeriesVisited(tracker: tracker.id, series: key) } }

    /// What this device keeps about it.
    func reload() {
        sources.reload(key)
        linkedTrackers = app.core.logErrors { try $0.otherTrackers(tracker: tracker.id, series: key) } ?? []
        goneFrom = app.core.logErrors { try $0.trackersWithout(tracker: tracker.id, series: key) } ?? []
        if let known = app.core.logErrors({ try $0.seriesOptions(tracker: tracker.id, series: key) }) { options = known }
    }
    /// After the user picked another cover or link of their own. `isChanged` is after a setting that can change what is on the page, such as comments.
    func refresh(isChanged: Bool = false) {
        if let cached = app.core.cachedSeries(tracker: tracker.id, id: id) { show(cached.value, again: isChanged) }
        if isChanged, let chapters { Task { await chapters.reloadCached() } }
    }
    /// Trackers without chapter lists show the one of the source.
    func sourcesChanged() {
        reload()
        refresh()
        guard let chapters else { return }
        Task {
            // This also runs after Undo, and the undone number of a chapter mustn't stay until the chapters are fetched, or offline.
            await chapters.reloadCached()
            chapters.refresh()
        }
    }

    private func show(_ new: SeriesPage, again: Bool = false) {
        let (old, item) = (key, new.info.item(preview: preview))
        (info, self.item) = (new.info, item)
        if key != old { reload() }
        chapters?.update(item, new.info)
        guard again || page != new.page else { return }
        shown.show(new.page, PageRef(id: "series", title: nil, params: [:]), tracker, app.core)
        let list = sections.lazy.compactMap { if case .chapters(let set)? = $0.content { set } else { nil } }.first
        if let list {
            if let chapters { chapters.languages = list.languages } else {
                chapters = ChapterListModel(tracker: tracker.id, item: item, info: new.info, languages: list.languages, sources: sources, app: app)
            }
        }
        // The next one is likely to be the same.
        let hasNumbers = sections.contains { if $0.section.tab == nil, case .numbers? = $0.content { true } else { false } }
        UserDefaults.standard.set(hasNumbers, forKey: "numbers \(tracker.id)")
        if !new.page.tabs.contains(where: { $0.id == tab }) { tab = new.page.tabs.first?.id ?? "" }
    }
    /// Whether the last page of this tracker had numbers above its tabs. Nothing before the first one.
    var hadStatistics: Bool? { UserDefaults.standard.object(forKey: "numbers \(tracker.id)") as? Bool }

    /// The tracker's own, such as its website and sharing.
    var buttons: [ActionButton] {
        sections.flatMap { section -> [ActionButton] in
            if section.section.tab == nil, case .buttons(let set)? = section.content { set.buttons } else { [] }
        }
    }

    func updateOptions(_ new: SeriesOptions) {
        let old = options
        guard app.core.showErrors({ try $0.setSeriesOptions(tracker: tracker.id, series: key, options: new) }) != nil else { return }
        options = new
        if new.autoDownload != old.autoDownload { app.downloads.queueAutoDownloads(tracker.id) }
        if new.title != old.title { app.coversChanged() }
        // What stands outside of the app, too.
        if new.isPrivate != old.isPrivate { app.historyChanged() }
    }
    func resolveGone(_ gone: GoneSeries, bringsBack: Bool) {
        app.offerUndo(app.core.showErrors { try $0.resolveRemovedSeries(tracker: gone.tracker, series: [gone.series], bringsBack: bringsBack) } ?? nil)
        app.librariesChanged()
        reload()
    }
    func dismissMatch(_ other: OtherTracker) {
        app.core.showErrors { try $0.dismissTrackerMatch(tracker: tracker.id, series: key, other: other.id) }
        reload()
    }
    func cancelReread() {
        guard let step = app.core.showErrors({ try $0.stopRereading(tracker: tracker.id, series: key) }) else { return }
        app.offerUndo(step)
        app.librariesChanged()
        app.historyChanged()
    }
}
