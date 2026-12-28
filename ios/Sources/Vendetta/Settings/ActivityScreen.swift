import SwiftUI
import VendettaCore

/// When trackers were reached, which changes they refused, and what checks in the background found.
// parity: settings.activity
struct ActivityScreen: View {
    /// Nil while it loads.
    @State private var activity: SyncActivity?
    @State private var selected: RefusedChange?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            if let activity {
                if !activity.trackers.isEmpty {
                    SwiftUI.Section {
                        ForEach(activity.trackers, id: \.id) { tracker in
                            let updated = tracker.reachedAt.map { T.activity.updated(ago: Dates.age(date($0))) } ?? T.activity.neverUpdated
                            let pending = tracker.pendingCount > 0 ? T.library.changesWaiting(Int(tracker.pendingCount)) : nil
                            lines(tracker.name, nil, [tracker.problem, updated, pending].compactMap(\.self))
                        }
                    }
                }
                if !activity.refused.isEmpty {
                    SwiftUI.Section { ForEach(activity.refused, id: \.self, content: row) } header: { Text(T.activity.refused) } footer: { Text(T.activity.refusedText) }
                }
                SwiftUI.Section {
                    ForEach(activity.checks, id: \.self) { check in
                        lines(check.trackerName, Dates.age(date(check.checkedAt)), check.problem.map { [$0] } ?? (check.found.isEmpty ? [T.activity.nothingNew] : check.found))
                    }
                    if AppSettings.shared.notifiesNewChapters, let tracker = app.tracker { NavigationLink(T.activity.silent) { SilentSeriesScreen(tracker: tracker) } }
                } header: { Text(T.activity.checks) } footer: {
                    if activity.checks.isEmpty { Text(T.activity.noChecks) }
                }
            }
        }
        .navigationTitle(T.activity.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            await load()
            // Many changes take a while to be sent, so the number counts down.
            while activity?.trackers.contains(where: { $0.pendingCount > 0 }) == true, (try? await Task.sleep(for: .seconds(3))) != nil { await load() }
        }
    }

    private func lines(_ title: String, _ time: String?, _ lines: [String]) -> some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(title).font(.subheadline.weight(.semibold))
                if let time { Text(time).font(.caption).foregroundStyle(palette.muted) }
            }
            ForEach(Array(lines.enumerated()), id: \.offset) { Text($1).font(.footnote).foregroundStyle(palette.muted) }
        }
    }
    private func row(_ change: RefusedChange) -> some View {
        Button { selected = change } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: change.cover, width: Sizes.cover)
                lines(change.title, nil, [change.text, "\(change.trackerName): \(change.reason)"]).multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .confirmationDialog(change.title, isPresented: Binding { selected == change } set: { if !$0 { selected = nil } }, titleVisibility: .visible) {
            Button(T.activity.sendAgain) {
                act {
                    try await $0.redoRefusedChange(tracker: change.tracker, series: change.series)
                    try await $0.sync(tracker: change.tracker, fetch: false)
                }
            }
            Button(T.activity.forget) { act { try $0.forgetRefusedChange(tracker: change.tracker, series: change.series) } }
        } message: { Text(change.text) }
    }

    private func act(_ work: @escaping (Vendetta) async throws -> Void) {
        Task {
            do { try await work(app.core) } catch { error.core.tell() }
            app.librariesChanged()
            await load()
        }
    }
    private func load() async {
        do { activity = try await app.core.runInBackground { try $0.syncActivity() } } catch { error.core.tell() }
    }
    private func date(_ seconds: Int64) -> Date { Date(timeIntervalSince1970: TimeInterval(seconds)) }
}

/// Those of which no notification comes, by the reason.
private struct SilentSeriesScreen: View {
    let tracker: Tracker
    @State private var groups: [SilentSeries]?
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            ForEach(groups ?? [], id: \.reason) { same in
                SwiftUI.Section(same.reason) {
                    ForEach(same.items, id: \.id) { item in
                        Button { app.show(item.id, of: tracker.id) } label: {
                            HStack(spacing: Sizes.gap) {
                                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                                Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                                Spacer(minLength: 0)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            if groups != nil { SwiftUI.Section {} footer: { Text(T.activity.silentText) } }
        }
        .navigationTitle(T.activity.silent)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do { groups = try await app.core.runInBackground { [tracker] in try $0.silentSeries(tracker: tracker.id) } } catch { error.core.tell() }
        }
    }
}
