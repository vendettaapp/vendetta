import SwiftUI
import VendettaCore

extension AppModel {
    /// The trackers that series of this tracker can be linked to. Those of the built-in tracker can also be linked without an account.
    func linkedTrackers(of tracker: Tracker) -> [Tracker] {
        trackers.filter { !$0.isBuiltIn && $0.id != tracker.id && (tracker.isBuiltIn || $0.account != nil) }
    }
}

/// Which other trackers a series is on. A change to one goes to all of them.
// parity: trackers.several
struct LinkedTrackersScreen: View {
    let tracker: Tracker
    let item: SeriesItem

    @State private var linkedTrackers: [OtherTracker] = []
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    ForEach(linkedTrackers, id: \.id) { other in
                        NavigationLink {
                            TrackerMatchPicker(tracker: tracker, item: item, other: other) { change(other, $0) }
                        } label: { row(other) }
                    }
                } footer: {
                    Text(tracker.isBuiltIn ? T.trackers.linkedTakesItAlong : T.trackers.keptTheSame(tracker: tracker.site)).muted()
                }
            }
            .navigationTitle(tracker.isBuiltIn ? T.trackers.linkToATracker : T.trackers.otherTrackers)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
            .onAppear(perform: reload)
        }
        .alert(for: $error)
    }

    private func row(_ other: OtherTracker) -> some View {
        HStack(spacing: Sizes.gap) {
            TrackerIcon(path: other.iconPath, size: 30)
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(other.name)
                Text(other.item.map { [$0.title, other.detail].compactMap(\.self).joined(separator: " · ") } ?? T.trackers.notTrackedTogether)
                    .font(.footnote).muted().lineLimit(2)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private func reload() {
        do { linkedTrackers = try app.core.otherTrackers(tracker: tracker.id, series: item.id) } catch { self.error = error.core }
    }
    private func change(_ other: OtherTracker, _ twin: SeriesItem?) {
        do {
            if let twin {
                try app.core.linkTrackerSeries(tracker: tracker.id, item: item, other: other.id, linked: twin)
            } else {
                try app.core.unlinkTrackerSeries(tracker: tracker.id, series: item.id, other: other.id)
            }
            app.librariesChanged()
            app.linksChanged()
        } catch { self.error = error.core }
        reload()
    }
}

/// Something to decide about another tracker, on the page of a series.
struct TrackerQuestion: View {
    let iconPath: String?
    let text: String
    let yes: (title: String, action: () -> Void)
    let no: (title: String, action: () -> Void)
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                TrackerIcon(path: iconPath, size: 24)
                Text(text).font(.subheadline)
            }
            HStack(spacing: 10) {
                PillButton(title: yes.title, action: yes.action)
                PillButton(title: no.title, action: no.action)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(palette.inset(14))
        .panel(palette)
        .padding(.horizontal, Sizes.margin)
    }
}

/// Finds the series on the other tracker and lets the user say which one it is.
private struct TrackerMatchPicker: View {
    let tracker: Tracker
    let item: SeriesItem
    let other: OtherTracker
    let picked: (SeriesItem?) -> Void

    @State private var options: [MatchOption<SeriesItem>]?
    @State private var error: CoreError?
    @State private var attempt = 0
    @Environment(AppModel.self) private var app

    var body: some View {
        Group {
            if let options {
                MatchChoice(
                    row: MatchRow(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? ""),
                    from: tracker.name, to: other.name, options: options, removal: T.trackers.stopTrackingTogether,
                    search: { try await app.core.searchImportCandidates(tracker: other.id, query: $0).map(option) },
                    pick: Binding(get: { other.item.map(option) }, set: { picked($0?.value) })
                )
            } else if let error {
                ErrorView(error: error) { attempt += 1 }
            } else {
                ProgressView(T.comments.lookingOn(name: other.name))
            }
        }
        .task(id: attempt) {
            guard options == nil else { return }
            error = nil
            do {
                let found = try await app.core.matchOnTracker(tracker: tracker.id, series: item.id, other: other.id)
                // What was picked stays on top.
                options = ([other.item].compactMap(\.self) + found.candidates.filter { $0.id != other.item?.id }).map(option)
            } catch { if !error.isCancellation { self.error = error.core } }
        }
    }

    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
}

/// Several series at once, for when a tracker comes later than the library.
struct TrackerMatchReview: View {
    let tracker: Tracker
    let other: Tracker
    let entries: [LibraryEntry]
    @Environment(AppModel.self) private var app

    var body: some View {
        // In the list across all trackers, some are on that one already.
        let items = Dictionary(entries.map(\.item).filter { !isListedFrom(series: $0.id, tracker: other.id) }.map { ($0.id, $0) }) { a, _ in a }
        MatchReview(
            title: T.trackers.linkTo(name: other.name), confirmLabel: T.trackers.link, confirmationText: { T.trackers.linkQuestion($0) }, from: tracker.name, to: other.name,
            rows: idsByTitle(titles: items.mapValues(\.title)).compactMap { items[$0] }.map { MatchRow(id: $0.id, title: $0.title, cover: $0.cover, detail: $0.subtitle ?? "") },
            findMatch: { series in
                let found = try await app.core.matchOnTracker(tracker: tracker.id, series: series, other: other.id)
                return MatchResult(isCertain: found.isCertain, options: found.candidates.map(option))
            },
            search: { try await app.core.searchImportCandidates(tracker: other.id, query: $0).map(option) },
            warning: T.trackers.linkedTakesItAlong
        ) { picks in
            for (series, twin) in picks {
                if let item = items[series] { try app.core.linkTrackerSeries(tracker: tracker.id, item: item, other: other.id, linked: twin) }
            }
            app.librariesChanged()
            app.linksChanged()
        }
    }

    private func option(_ item: SeriesItem) -> MatchOption<SeriesItem> {
        MatchOption(id: item.id, title: item.title, cover: item.cover, detail: item.subtitle ?? "", value: item)
    }
}

extension Tracker: Identifiable {}
