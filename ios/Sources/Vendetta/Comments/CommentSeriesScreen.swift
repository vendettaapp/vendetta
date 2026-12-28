import SwiftUI
import VendettaCore

/// Which series it is on the other site, for when its name doesn't settle that.
// parity: comments.series
struct CommentSeriesScreen: View {
    let provider: String
    let series: String
    @State private var seriesToMatch: MatchRow?
    @State private var options: [MatchOption<SeriesItem>] = []
    @State private var picked: SeriesItem?
    @State private var error: CoreError?
    @State private var retryCount = 0
    @Environment(AppModel.self) private var app

    var body: some View {
        Group {
            if let tracker = app.tracker, let site, let seriesToMatch {
                MatchChoice(row: seriesToMatch, from: tracker.name, to: site.name, options: options, removal: T.comments.lookForItAgain,
                            search: { try await app.core.searchCommentSeries(provider: provider, query: $0).map(option) },
                            pick: Binding(get: { picked.map(option) }, set: { pick($0?.value, tracker) }))
            } else if let error {
                ErrorView(error: error) { retryCount += 1 }
            } else {
                ProgressView(T.comments.lookingOn(name: site?.name ?? ""))
            }
        }
        .alert(for: Binding(get: { seriesToMatch == nil ? nil : error }, set: { error = $0 }))
        .task(id: retryCount) {
            guard seriesToMatch == nil, let tracker = app.tracker else { return }
            error = nil
            do {
                picked = try app.core.commentSeries(provider: provider, tracker: tracker.id, series: series)
                options = try await app.core.matchCommentSeries(provider: provider, tracker: tracker.id, series: series).candidates.map(option)
                let info = app.core.cachedSeries(tracker: tracker.id, id: series)?.value.info
                seriesToMatch = MatchRow(id: series, title: info?.title ?? "", cover: info?.cover, detail: "")
            } catch { if !error.isCancellation { self.error = error.core } }
        }
    }

    private var site: CommentsProvider? { app.comments.first { $0.id == provider } }
    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
    private func pick(_ item: SeriesItem?, _ tracker: Tracker) {
        picked = item
        Task { do { try await app.updateCommentSettings { try $0.setCommentSeries(provider: provider, tracker: tracker.id, series: series, item: item) } } catch { self.error = error.core } }
    }
}
