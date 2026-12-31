import SwiftUI
import VendettaCore

/// Where linked series have another status, chapter or score, and what could be linked. The user says what counts.
// parity: trackers.compare
struct CompareTrackersScreen: View {
    /// Whose library this was opened from.
    let tracker: Tracker

    @State private var trackers: [Tracker] = []
    /// Nothing is whichever is further.
    @State private var main: String?
    @State private var differences: [TrackerDifference]?
    @State private var excludedSeries: Set<String> = []
    @State private var unlinked: [(tracker: Tracker, entries: [LibraryEntry])] = []
    @State private var linking: Tracker?
    /// Goes up when series were linked.
    @State private var reviews = 0
    /// Why there is nothing to compare.
    @State private var loadError: CoreError?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    let choices = [(String?.none, T.trackers.whicheverIsFurther)] + trackers.map { (Optional($0.id), $0.isBuiltIn ? T.everything.thisDevice : $0.name) }
                    ChoiceRow(value: main, options: choices, name: T.trackers.whatCounts, change: { main = $0 }) { Text(T.trackers.whatCounts) }
                    if let differences, !differences.isEmpty {
                        let picked = differences.count - excludedSeries.count
                        Button(T.trackers.makeSame(picked)) { Task { await resolveDifferences() } }.disabled(picked == 0)
                    }
                } footer: {
                    if differences?.isEmpty == true { Text(T.trackers.allTheSame).muted() }
                }
                if let differences {
                    if !differences.isEmpty { SwiftUI.Section { ForEach(differences, id: \.id, content: row) } }
                } else if let loadError {
                    ErrorView(error: loadError, compact: true) { await reload() }.listRowBackground(Color.clear)
                } else {
                    ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear)
                }
                if !unlinked.isEmpty {
                    SwiftUI.Section(T.trackers.notLinkedYet) {
                        ForEach(unlinked, id: \.tracker.id) { other in
                            Button { linking = other.tracker } label: {
                                HStack(spacing: Sizes.gap) {
                                    TrackerIcon(path: other.tracker.iconPath, size: 30)
                                    Text(other.tracker.name)
                                    Spacer(minLength: 0)
                                    Text("\(other.entries.count)").muted().monospacedDigit()
                                }
                            }
                            .foregroundStyle(Color.primary)
                        }
                    }
                }
            }
            .navigationTitle(T.trackers.compare)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
            .sheet(item: $linking, onDismiss: { reviews += 1 }) { other in
                TrackerMatchReview(tracker: tracker, other: other, entries: unlinked.first { $0.tracker.id == other.id }?.entries ?? [])
            }
        }
        .alert(for: $error)
        .task(id: [main, "\(reviews)"]) { await reload() }
    }

    private func row(_ series: TrackerDifference) -> some View {
        let isPicked = !excludedSeries.contains(series.id)
        return Button {
            if excludedSeries.remove(series.id) == nil { excludedSeries.insert(series.id) }
        } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: series.cover, width: Sizes.cover)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(series.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    ForEach(series.changes, id: \.name) { change in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            TrackerIcon(path: change.iconPath, size: 14).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 2 }
                            Text("\(change.before) → \(change.after)").font(.footnote).muted()
                        }
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("\(change.name): \(change.before) → \(change.after)")
                    }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                Image(systemName: isPicked ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isPicked ? palette.mark : palette.muted)
            }
        }
        .foregroundStyle(Color.primary)
        .accessibilityAddTraits(isPicked ? .isSelected : [])
    }

    private func reload() async {
        loadError = nil
        let others = app.linkedTrackers(of: tracker)
        do {
            let found = try await app.core.runInBackground { [main, own = tracker.id] core in
                (try core.comparableTrackers(), try core.trackerDifferences(main: main), try others.map { ($0, try core.unlinkedSeries(tracker: own, other: $0.id)) })
            }
            guard !Task.isCancelled else { return }
            (trackers, differences, excludedSeries) = (found.0, found.1, [])
            unlinked = found.2.filter { !$0.1.isEmpty }.map { (tracker: $0.0, entries: $0.1) }
        } catch { if differences == nil { loadError = error.core } else { self.error = error.core } }
    }
    private func resolveDifferences() async {
        do {
            let ids = (differences ?? []).map(\.id).filter { !excludedSeries.contains($0) }
            app.offerUndo(try await app.core.runInBackground { [main] in try $0.resolveTrackerDifferences(main: main, ids: ids) })
            app.librariesChanged()
            dismiss()
        } catch { self.error = error.core }
    }
}
