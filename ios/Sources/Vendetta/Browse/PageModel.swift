import Foundation
import Observation
import VendettaCore

typealias PageSection = VendettaCore.Section

/// Loads one section, and its next batches while the reader scrolls.
@Observable
final class SectionModel {
    let section: PageSection
    private(set) var content: Component?
    private(set) var error: CoreError?
    private(set) var isLoading = false
    private(set) var cursor: String?
    /// Why the next batch didn't come.
    private(set) var moreError: CoreError?
    var selected: [String: String]
    /// The selection that `content` is about.
    private(set) var answered: [String: String] = [:]
    /// The selection that `content` is an up-to-date answer to.
    private var loaded: [String: String]?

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
        answered = selected
    }

    var hasMore: Bool { cursor != nil }

    /// Shows what is already known, then asks the tracker unless that was a moment ago.
    func load(force: Bool = false) async {
        guard section.component == nil else { return }
        let wanted = selected
        if !force, content != nil, loaded == wanted { return }
        if !force, let cached = core.cachedSection(tracker: tracker, page: page, section: section.id, selected: wanted) {
            content = cached.value.component
            answered = wanted
            cursor = cached.value.cursor
            error = nil
            loaded = cached.ageSeconds < 60 ? wanted : nil
            if cached.ageSeconds < 60 { return }
        }
        isLoading = true
        defer { if wanted == selected { isLoading = false } }
        do {
            let new = try await core.section(tracker: tracker, page: page, section: section.id, selected: wanted, cursor: nil)
            guard wanted == selected, !Task.isCancelled else { return }
            content = new.component
            answered = wanted
            cursor = new.cursor
            (error, moreError) = (nil, nil)
            loaded = wanted
        } catch {
            guard wanted == selected, !error.isCancellation else { return }
            self.error = error.core
        }
    }

    func loadMore() async {
        guard let next = cursor, !isLoading else { return }
        let wanted = selected
        isLoading = true
        defer { isLoading = false }
        moreError = nil
        do {
            let new = try await core.section(tracker: tracker, page: page, section: section.id, selected: wanted, cursor: next)
            guard wanted == selected, cursor == next else { return }
            content = content?.appending(new.component)
            cursor = new.cursor == next ? nil : new.cursor
        } catch {
            if !error.isCancellation { moreError = error.core }
        }
    }
}

extension Component {
    func appending(_ more: Component) -> Component {
        func joined(_ a: [SeriesItem], _ b: [SeriesItem], by name: KeyPath<SeriesItem, String> = \.id) -> [SeriesItem] {
            let known = Set(a.map { $0[keyPath: name] })
            return a + b.filter { !known.contains($0[keyPath: name]) }
        }
        switch (self, more) {
        case (.series(var a), .series(var b)):
            a.items = joined(a.items, b.items, by: a.layout == .updates ? \.release : \.id)
            // A day can go on in the next batch.
            if let last = a.groups.indices.last, let first = b.groups.first, a.groups[last].title == first.title {
                a.groups[last].items = joined(a.groups[last].items, first.items)
                b.groups.removeFirst()
            }
            a.groups += b.groups
            return .series(a)
        case (.links(var a), .links(var b)):
            if let last = a.groups.indices.last, let first = b.groups.first, a.groups[last].title == first.title {
                a.groups[last].links += first.links
                b.groups.removeFirst()
            }
            a.groups += b.groups
            return .links(a)
        case (.collections(var a), .collections(let b)): a.items += b.items; return .collections(a)
        case (.people(var a), .people(let b)): a.items += b.items; return .people(a)
        case (.facts(var a), .facts(let b)): a.rows += b.rows; return .facts(a)
        case (.comments(var a), .comments(let b)): a.items += b.items; return .comments(a)
        case (.pictures(var a), .pictures(let b)): a.items += b.items; return .pictures(a)
        default: return self
        }
    }
    var isIntro: Bool { if case .text(let set) = self { set.layout == .intro } else { false } }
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

    func load(_ ref: PageRef, tracker: Tracker, core: Vendetta, force: Bool = false) async {
        if page == nil, let cached = core.cachedPage(tracker: tracker.id, page: ref) {
            show(cached.value, ref, tracker, core)
        }
        do {
            let new = try await core.page(tracker: tracker.id, page: ref)
            error = nil
            if new != page { show(new, ref, tracker, core) }
        } catch {
            if !error.isCancellation, page == nil { self.error = error.core }
        }
        if force {
            await withTaskGroup { group in
                for s in sections where s.content != nil || s.error != nil { group.addTask { await s.load(force: true) } }
            }
        }
    }

    /// After the reader changed it.
    func rearrange(_ ref: PageRef, tracker: Tracker, core: Vendetta) {
        if let cached = core.cachedPage(tracker: tracker.id, page: ref), cached.value != page { show(cached.value, ref, tracker, core) }
    }

    func reset() {
        page = nil
        sections = []
        error = nil
    }

    func show(_ page: Page, _ ref: PageRef, _ tracker: Tracker, _ core: Vendetta) {
        self.page = page
        // What only moved doesn't load again.
        let known = Dictionary(sections.map { ($0.section.id, $0) }, uniquingKeysWith: { a, _ in a })
        sections = page.sections.map { section in
            if let same = known[section.id], same.section == section { same } else { SectionModel(section: section, page: ref, tracker: tracker.id, core: core) }
        }
    }
}
