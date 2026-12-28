import SwiftUI
import VendettaCore

/// Changes that the tracker doesn't have yet, and what keeps them here.
// parity: library.waiting
struct PendingChangesScreen: View {
    let tracker: Tracker
    let library: LibraryModel
    @State private var changes: [PendingChange] = []
    @State private var changeToDiscard: PendingChange?
    @State private var isRetrying = false
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    Button(T.library.tryAgain) {
                        isRetrying = true
                        Task {
                            await library.refresh(force: true)
                            isRetrying = false
                        }
                    }
                    .disabled(isRetrying)
                } footer: { Text(T.library.waitingText) }
                SwiftUI.Section { ForEach(changes, id: \.self, content: row) }
            }
            .navigationTitle(T.library.waiting)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .task(id: library.revision) {
            let found = try? await app.core.runInBackground { [tracker] in $0.logErrors { try $0.pendingChanges(tracker: tracker.id) } }
            guard let found, !Task.isCancelled else { return }
            changes = found
            if found.isEmpty { dismiss() }
        }
    }

    private func row(_ change: PendingChange) -> some View {
        Button { changeToDiscard = change } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: change.cover, width: Sizes.cover)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(change.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    Text(change.text).font(.footnote).foregroundStyle(.secondary)
                    if let reason = change.reason { Text("\(change.trackerName): \(reason)").font(.footnote).foregroundStyle(.secondary) }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
        }
        .foregroundStyle(Color.primary)
        .confirmationDialog(T.library.discardQuestion(tracker: change.trackerName), isPresented: Binding { changeToDiscard == change } set: { if !$0 { changeToDiscard = nil } }, titleVisibility: .visible) {
            Button(T.library.discardChange, role: .destructive) {
                app.core.showErrors { try $0.discardPendingChange(tracker: change.tracker, series: change.series) }
                app.librariesChanged()
                // One that comes back into the library needs its details again.
                Task { await library.refresh() }
            }
        } message: { Text(change.text) }
    }
}

/// How far many changes have been sent, such as after an import.
// parity: library.sending
struct SendProgressBar: View {
    let progress: SendProgress

    var body: some View {
        ProgressView(value: Double(progress.sent), total: Double(max(progress.total, 1)))
            .accessibilityLabel(T.library.changesWaiting(Int(progress.total - progress.sent)))
    }

    /// Keeps `progress` up to date for as long as the task runs. Without a tracker it is about all of them.
    static func watch(_ core: Vendetta, tracker: String?, _ show: @MainActor (SendProgress?) -> Void) async {
        repeat {
            do { show(try await core.runInBackground { try $0.sendProgress(tracker: tracker) }) } catch { return }
        } while (try? await Task.sleep(for: .seconds(3))) != nil
    }
}
