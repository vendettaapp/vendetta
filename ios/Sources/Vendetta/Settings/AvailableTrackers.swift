import SwiftUI
import VendettaCore

struct MoreTrackersScreen: View {
    var body: some View {
        ThemedList {
            AvailableTrackers()
            RepositoriesLink()
        }
        .navigationTitle(T.trackers.addATracker)
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// Trackers that haven't been added yet.
struct AvailableTrackers: View {
    @Environment(AppModel.self) private var app
    @State private var installing: Offer?
    @State private var error: CoreError?

    /// Two repositories can offer the same tracker.
    private struct Offer: Hashable {
        let id: String
        let repository: String?
        init(_ tracker: AvailableTracker) { (id, repository) = (tracker.id, tracker.repository) }
    }

    var body: some View {
        let available = ((try? app.core.availableTrackers()) ?? []).filter { a in !app.trackers.contains { $0.id == a.id } }
        if !available.isEmpty {
            SwiftUI.Section {
                ForEach(available, id: \.offer) { tracker in
                    HStack(spacing: 12) {
                        if let icon = tracker.iconUrl {
                            RemoteImage(icon, size: 44).frame(width: 44, height: 44).clipShape(.rect(cornerRadius: 10.5, style: .continuous))
                        } else {
                            TrackerIcon(path: tracker.iconPath, size: 44)
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(tracker.name).font(.headline)
                            Text(tracker.version == nil ? T.common.needsVendetta(version: tracker.needsAppVersion ?? "") : tracker.description)
                                .font(.caption).foregroundStyle(.secondary)
                            if let name = tracker.repositoryName { Text(T.common.fromPlace(name: name)).font(.caption2).foregroundStyle(.tertiary) }
                        }
                        Spacer()
                        Button(T.common.add) { add(tracker) }
                            .buttonStyle(.borderedProminent)
                            .buttonBorderShape(.capsule)
                            .disabled(tracker.version == nil || installing != nil)
                            .accessibilityLabel(T.common.addNamed(name: tracker.name))
                    }
                    .padding(.vertical, 4)
                }
                if let error { Text(error.detail).font(.footnote).foregroundStyle(.red) }
            }
        }
    }

    private func add(_ tracker: AvailableTracker) {
        error = nil
        installing = Offer(tracker)
        Task {
            do { try await app.install(tracker) } catch { self.error = error.core }
            installing = nil
        }
    }
}

private extension AvailableTracker {
    var offer: String { "\(repository ?? "") \(id)" }
}
