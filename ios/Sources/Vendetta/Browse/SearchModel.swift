import Foundation
import Observation
import VendettaCore

// parity: search.query, sources.search
@Observable
final class SearchModel {
    private(set) var items: [SeriesItem] = []
    private(set) var error: CoreError?
    private(set) var isLoading = false
    private(set) var hasLoaded = false
    private(set) var cursor: String?
    /// Why the next batch didn't come.
    private(set) var moreError: CoreError?
    private(set) var available: [Filter] = []
    /// Such as which sources couldn't be searched.
    private(set) var notes: [String] = []
    private var latest = 0
    private var filterLoads = 0

    func loadFilters(_ tracker: Tracker, _ core: Vendetta, chosen: [String: FilterValue]) async {
        filterLoads += 1
        let mine = filterLoads
        do {
            let found = try await core.searchFilters(tracker: tracker.id, chosen: chosen)
            if mine == filterLoads, !Task.isCancelled { available = found }
        } catch {
            if !error.isCancellation { Device.logger.error("no search filters: \(error, privacy: .public)") }
        }
    }

    func search(_ tracker: Tracker, _ core: Vendetta, query: String, filters: [String: FilterValue]) async {
        latest += 1
        let mine = latest
        isLoading = true
        defer { if mine == latest { isLoading = false } }
        do {
            let found = try await core.search(tracker: tracker.id, query: query, filters: filters, cursor: nil)
            guard mine == latest, !Task.isCancelled else { return }
            items = found.items
            notes = [found.note].compactMap(\.self)
            cursor = found.cursor
            (error, moreError) = (nil, nil)
            hasLoaded = true
        } catch {
            guard mine == latest, !error.isCancellation else { return }
            (items, notes) = ([], [])
            cursor = nil
            self.error = error.core
        }
    }

    func more(_ tracker: Tracker, _ core: Vendetta, query: String, filters: [String: FilterValue]) async {
        guard let next = cursor, !isLoading else { return }
        let mine = latest
        isLoading = true
        defer { if mine == latest { isLoading = false } }
        moreError = nil
        do {
            let found = try await core.search(tracker: tracker.id, query: query, filters: filters, cursor: next)
            guard mine == latest else { return }
            let known = Set(items.map(\.id))
            items += found.items.filter { !known.contains($0.id) }
            notes += [found.note].compactMap(\.self)
            cursor = found.cursor == next ? nil : found.cursor
        } catch {
            if mine == latest, !error.isCancellation { moreError = error.core }
        }
    }
}
