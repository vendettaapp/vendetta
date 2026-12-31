import SwiftUI
import VendettaCore

/// When trackers were reached, and which changes they refused.
// parity: settings.activity
struct ActivityScreen: View {
    /// Nil while it loads.
    @State private var activity: SyncActivity?
    @State private var selected: RefusedChange?
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            if let activity {
                if !activity.trackers.isEmpty {
                    SwiftUI.Section {
                        ForEach(activity.trackers, id: \.id) { tracker in
                            let updated = tracker.reachedAt.map { T.activity.updated(ago: Dates.age(Date(timeIntervalSince1970: TimeInterval($0)))) } ?? T.activity.neverUpdated
                            let pending = tracker.pendingCount > 0 ? T.library.changesWaiting(Int(tracker.pendingCount)) : nil
                            ActivityLines(title: tracker.name, lines: [tracker.problem, updated, pending].compactMap(\.self))
                        }
                    }
                }
                if !activity.refused.isEmpty {
                    SwiftUI.Section { ForEach(activity.refused, id: \.self, content: row) } header: { Text(T.activity.refused).muted() } footer: { Text(T.activity.refusedText).muted() }
                }
                SwiftUI.Section { NavigationLink(T.activity.lastChecks) { LastChecksScreen() } }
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

    private func row(_ change: RefusedChange) -> some View {
        Button { selected = change } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: change.cover, width: Sizes.cover)
                ActivityLines(title: change.title, lines: [change.text, "\(change.trackerName): \(change.reason)"]).multilineTextAlignment(.leading)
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
}

private struct ActivityLines: View {
    let title: String
    var time: String?
    let lines: [String]
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(title).font(.subheadline.weight(.semibold))
                if let time { Text(time).font(.caption).foregroundStyle(palette.muted) }
            }
            ForEach(Array(lines.enumerated()), id: \.offset) { Text($1).font(.footnote).foregroundStyle(palette.muted) }
        }
    }
}

/// What checks in the background found, and when the next one can come.
// parity: settings.last-checks
struct LastChecksScreen: View {
    /// Nil while it loads.
    @State private var activity: SyncActivity?
    @State private var nextCheck: Date?
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            if let activity {
                SwiftUI.Section {
                    ForEach(activity.checks, id: \.self) { check in
                        ActivityLines(title: check.trackerName, time: Dates.age(Date(timeIntervalSince1970: TimeInterval(check.checkedAt))), lines: check.lines)
                    }
                } footer: { Text(note(activity)).muted() }
            }
        }
        .navigationTitle(T.activity.lastChecks)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            nextCheck = await Notifications.shared.nextCheck()
            do { activity = try await app.core.runInBackground { try $0.syncActivity() } } catch { error.core.tell() }
        }
    }

    private func note(_ activity: SyncActivity) -> String {
        guard activity.needsChecks else { return T.activity.checksOff }
        let next = nextCheck.map { T.activity.nextCheck(time: $0.text(date: .omitted, time: .shortened)) }
        return [activity.checks.isEmpty ? T.activity.noChecks : nil, next].compactMap(\.self).joined(separator: "\n\n")
    }
}

/// Those of which no notification comes, by the reason.
// parity: settings.silent-series
struct SilentSeriesScreen: View {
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
            if let groups { SwiftUI.Section {} footer: { Text(groups.isEmpty ? T.activity.silentNone : T.activity.silentText).muted() } }
        }
        .navigationTitle(T.activity.silent)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do { groups = try await app.core.runInBackground { [tracker] in try $0.silentSeries(tracker: tracker.id) } } catch { error.core.tell() }
        }
    }
}
