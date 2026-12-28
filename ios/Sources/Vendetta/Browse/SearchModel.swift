import Foundation
import Observation
import VendettaCore

// parity: search.query, sources.search
@Observable
final class SearchModel {
    private(set) var items: [SeriesItem] = []
    /// The results of each source for the items that several sources have.
    private(set) var copies: [String: [SeriesItem]] = [:]
    private(set) var error: CoreError?
    private(set) var isLoading = false
    private(set) var hasLoaded = false
    private(set) var cursor: String?
    /// Why the next page of results couldn't be loaded.
    private(set) var moreError: CoreError?
    private(set) var available: [Filter] = []
    /// A note about the results, such as which sources couldn't be searched.
    private(set) var notice: String?
    /// Sources that couldn't be searched before their site's check is passed.
    private(set) var wantedCheck: WantedCheck?
    /// What the settings hide of what was found.
    private(set) var hidden: [SeriesItem] = []
    private var requestNumber = 0
    private var filterLoadNumber = 0

    /// What the search field says when only one source is chosen.
    // parity: search.one-source
    func hint(_ tracker: Tracker, filters: [String: FilterValue]) -> String? { searchHint(leadingFilter: tracker.leadingFilter, available: available, chosen: filters) }

    func loadFilters(_ tracker: Tracker, _ core: Vendetta, chosen: [String: FilterValue]) async {
        filterLoadNumber += 1
        let mine = filterLoadNumber
        do {
            let found = try await core.fetchSearchFilters(tracker: tracker.id, chosen: chosen)
            if mine == filterLoadNumber, !Task.isCancelled, available != found { available = found }
        } catch {
            if !error.isCancellation { Logbook.add(.warning, .trackers, "The filters of the search couldn't be loaded: \(error.logText)") }
        }
    }

    func search(_ tracker: Tracker, _ core: Vendetta, query: String, filters: [String: FilterValue]) async {
        requestNumber += 1
        let mine = requestNumber
        isLoading = true
        defer { if mine == requestNumber { isLoading = false } }
        do {
            let found = try await core.search(tracker: tracker.id, query: query, filters: filters, cursor: nil)
            guard mine == requestNumber, !Task.isCancelled else { return }
            (items, copies) = (found.items, found.copies)
            (notice, wantedCheck, hidden) = (found.note, found.wantedCheck, found.hidden)
            cursor = found.cursor
            (error, moreError) = (nil, nil)
            hasLoaded = true
        } catch {
            guard mine == requestNumber, !error.isCancellation else { return }
            (items, copies, notice, wantedCheck, hidden) = ([], [:], nil, nil, [])
            cursor = nil
            self.error = error.core
        }
    }

    func loadMore(_ tracker: Tracker, _ core: Vendetta, query: String, filters: [String: FilterValue]) async {
        guard let cursor, !isLoading else { return }
        let mine = requestNumber
        isLoading = true
        defer { if mine == requestNumber { isLoading = false } }
        moreError = nil
        do {
            let found = try await core.fetchMoreSearchResults(tracker: tracker.id, query: query, filters: filters, shown: SearchResults(items: items, cursor: cursor, note: notice, wantedCheck: wantedCheck, hidden: hidden, copies: copies))
            guard mine == requestNumber else { return }
            (items, copies) = (found.items, found.copies)
            (notice, wantedCheck, hidden) = (found.note, found.wantedCheck, found.hidden)
            self.cursor = found.cursor
        } catch {
            if mine == requestNumber, !error.isCancellation { moreError = error.core }
        }
    }
}
