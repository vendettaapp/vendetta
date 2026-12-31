import SwiftUI
import VendettaCore

/// One tracker: the signed-in account, its own settings, and signing out.
// parity: trackers.page
struct TrackerScreen: View {
    let id: String
    /// A setting to show right away.
    var row: String?
    let done: () -> Void
    /// Stays there while the settings close.
    @State private var isOtherTracker = false
    @State private var isRemoving = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        if let tracker = app.trackers.first(where: { $0.id == id }) {
            SettingsForm(kind: .page(.tracker), tracker: tracker, row: row) {
                if isOtherTracker {
                    SwiftUI.Section {
                        Button(T.trackers.use(tracker: tracker.name)) {
                            app.select(tracker)
                            // The other one is there before the settings slide away from it.
                            Task {
                                try? await Task.sleep(for: .milliseconds(100))
                                done()
                            }
                        }
                    } footer: { Text(T.trackers.comeFrom(tracker: tracker.name)).muted() }
                }
                if tracker.canLogin { AccountSection(tracker: tracker) }
            } more: {
                SwiftUI.Section {
                    LabeledContent(T.trackers.version, value: tracker.version)
                } footer: { Text(tracker.description).muted() }
                if !tracker.isBuiltIn { SwiftUI.Section {
                    Button(T.common.removeNamed(name: tracker.name), role: .destructive) { isRemoving = true }
                        .confirmationDialog(T.common.removeQuestion(name: tracker.name), isPresented: $isRemoving, titleVisibility: .visible) {
                            Button(T.common.remove, role: .destructive) {
                                Task { do { try await app.remove(id); dismiss() } catch { self.error = error.core } }
                            }
                        } message: { Text(tracker.removalWarning) }
                } }
            }
            .onAppear { isOtherTracker = id != app.tracker?.id }
            .navigationTitle(tracker.name)
            .navigationBarTitleDisplayMode(.inline)
            .alert(for: $error)
        }
    }
}

private extension Tracker {
    /// What to know before removing it.
    var removalWarning: String { account == nil ? T.trackers.youCanAddItAgain : T.trackers.signsOutToo(tracker: name) }
}

extension Tracker {
    /// For sentences such as "Your library on AniList". The one that is part of the app is called "Sources", which only works as a title.
    var site: String { isBuiltIn ? "Vendetta" : name }
}
