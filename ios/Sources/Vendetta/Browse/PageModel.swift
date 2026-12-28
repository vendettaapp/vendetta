import Foundation
import Observation
import VendettaCore

typealias PageSection = VendettaCore.Section

/// Loads one section, and its next batches while the user scrolls.
@Observable
final class SectionModel {
    let section: PageSection
    private(set) var content: Component?
    private(set) var error: CoreError?
    /// When `content` was loaded.
    private(set) var loadedAt: Date?
    private(set) var isLoading = false
    private(set) var cursor: String?
    /// What the settings hide of this list.
    private(set) var hidden: [SeriesItem] = []
    /// Why the next batch couldn't be loaded.
    private(set) var moreError: CoreError?
    var selected: [String: String]
    /// The selection that `content` was loaded for.
    private(set) var contentSelection: [String: String] = [:]
    /// The selection that `content` is an up-to-date answer to.
    private var freshSelection: [String: String]?
    /// Counts loads, as an older one may still be on its way.
    private var requestNumber = 0

    private let core: Vendetta
    private let tracker: String
    private let page: PageRef

    init(section: PageSection, page: PageRef, tracker: String, core: Vendetta) {
        self.section = section
        self.page = page
        self.tracker = tracker
        self.core = core
        content = section.component
        selected = Dictionary(uniqueKeysWithValues: section.selectors.compactMap { s in
            (s.selected ?? s.options.first?.id).map { (s.id, $0) }
        })
        contentSelection = selected
    }

    var hasMore: Bool { cursor != nil }

    /// Shows the cached content, then fetches it from the tracker unless the cache is still fresh.
    func load(force: Bool = false) async {
        guard section.component == nil else { return }
        let wanted = selected
        if !force, content != nil, freshSelection == wanted { return }
        if !force, let cached = core.cachedSection(tracker: tracker, page: page, section: section.id, selected: wanted) {
            content = cached.value.component
            loadedAt = .now - Double(cached.ageSeconds)
            contentSelection = wanted
            (cursor, hidden) = (cached.value.cursor, cached.value.hidden)
            error = nil
            freshSelection = cached.isFresh ? wanted : nil
            if cached.isFresh { return }
        }
        requestNumber += 1
        let mine = requestNumber
        isLoading = true
        defer { if mine == requestNumber { isLoading = false } }
        do {
            let new = try await core.fetchSection(tracker: tracker, page: page, section: section.id, selected: wanted, cursor: nil)
            guard mine == requestNumber, wanted == selected, !Task.isCancelled else { return }
            content = new.component
            loadedAt = .now
            contentSelection = wanted
            (cursor, hidden) = (new.cursor, new.hidden)
            (error, moreError) = (nil, nil)
            freshSelection = wanted
        } catch {
            guard mine == requestNumber, wanted == selected, !error.isCancellation else { return }
            self.error = error.core
        }
    }

    func loadMore() async {
        guard let content, let cursor, !isLoading else { return }
        let wanted = selected
        let mine = requestNumber
        isLoading = true
        defer { if mine == requestNumber { isLoading = false } }
        moreError = nil
        do {
            let new = try await core.fetchMoreSectionItems(tracker: tracker, page: page, section: section.id, selected: wanted, shown: SectionContent(component: content, cursor: cursor, hidden: hidden))
            guard mine == requestNumber, wanted == selected, self.cursor == cursor else { return }
            self.content = new.component
            (self.cursor, hidden) = (new.cursor, new.hidden)
        } catch {
            if mine == requestNumber, wanted == selected, !error.isCancellation { moreError = error.core }
        }
    }
}

extension Component {
    var isIntro: Bool { if case .text(let set) = self { set.layout == .intro } else { false } }
    /// The only thing on a page that is empty otherwise.
    var isPageText: Bool { if case .text(let set) = self { set.layout == .page } else { false } }
    var isButtons: Bool { if case .buttons = self { true } else { false } }
    /// Rows down the page, which can be covers instead.
    var isSeriesList: Bool {
        guard case .series(let set) = self else { return false }
        return set.groups.isEmpty && set.library == nil && [.compact, .rows, .ranking, .updates].contains(set.layout)
    }
}

/// A page's layout and the models of its sections.
// parity: app.offline
@Observable
final class PageModel {
    private(set) var page: Page?
    private(set) var sections: [SectionModel] = []
    private(set) var error: CoreError?
    /// Why the page couldn't be refreshed, and when the content that shows was loaded.
    private var refreshError: (error: CoreError, since: Date?)?
    private var loadedAt: Date?
    var outdatedContent: (error: CoreError, since: Date?)? {
        refreshError ?? sections.first { $0.content != nil && $0.error != nil }.flatMap { section in section.error.map { ($0, section.loadedAt) } }
    }

    func load(_ ref: PageRef, tracker: Tracker, core: Vendetta, force: Bool = false) async {
        if page == nil, let cached = core.cachedPage(tracker: tracker.id, page: ref) {
            loadedAt = .now - Double(cached.ageSeconds)
            show(cached.value, ref, tracker, core)
        }
        do {
            let new = try await core.fetchPage(tracker: tracker.id, page: ref)
            // It may be about another tracker by now.
            guard !Task.isCancelled else { return }
            (error, refreshError, loadedAt) = (nil, nil, .now)
            if new != page { show(new, ref, tracker, core) }
        } catch {
            if error.isCancellation { return }
            if page == nil { self.error = error.core } else { refreshError = (error.core, loadedAt) }
        }
        if force {
            await withTaskGroup { group in
                for s in sections where s.content != nil || s.error != nil { group.addTask { await s.load(force: true) } }
            }
        }
    }

    /// Applies changes that the user has made to the layout.
    func applyLayout(_ ref: PageRef, tracker: Tracker, core: Vendetta) {
        if let cached = core.cachedPage(tracker: tracker.id, page: ref), cached.value != page { show(cached.value, ref, tracker, core) }
    }

    func reset() {
        page = nil
        sections = []
        (error, refreshError, loadedAt) = (nil, nil, nil)
    }

    func show(_ page: Page, _ ref: PageRef, _ tracker: Tracker, _ core: Vendetta) {
        self.page = page
        // Sections that only moved don't load again.
        let known = Dictionary(sections.map { ($0.section.id, $0) }, uniquingKeysWith: { a, _ in a })
        sections = page.sections.map { section in
            if let same = known[section.id], same.section == section { same } else { SectionModel(section: section, page: ref, tracker: tracker.id, core: core) }
        }
    }
}
