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
    @State private var installing: TrackerItem?
    @State private var error: CoreError?

    /// Two repositories can offer the same tracker.
    private struct TrackerItem: Hashable {
        let id: String
        let repository: String?
        init(_ tracker: AvailableTracker) { (id, repository) = (tracker.id, tracker.repository) }
    }

    var body: some View {
        let available = (app.core.logErrors { try $0.fetchAvailableTrackers() } ?? []).filter { a in !app.trackers.contains { $0.id == a.id } }
        if !available.isEmpty {
            SwiftUI.Section {
                ForEach(available, id: \.rowId) { tracker in
                    AvailableTrackerRow(offer: tracker, iconSize: 44, font: .headline) { add(tracker) }.disabled(installing != nil).padding(.vertical, 4)
                }
                if let error { Text(error.short).font(.footnote).foregroundStyle(.red) }
            }
        }
    }

    private func add(_ tracker: AvailableTracker) {
        error = nil
        installing = TrackerItem(tracker)
        Task {
            do { try await app.install(tracker) } catch { self.error = error.core }
            installing = nil
        }
    }
}

/// A tracker or a place with comments that can be added.
struct AvailableTrackerRow: View {
    let offer: AvailableTracker
    let iconSize: CGFloat
    var font = Font.body
    let add: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        LabelValueLayout(spacing: Sizes.gap, below: Sizes.gap) {
            if let icon = offer.iconUrl {
                RemoteImage(icon, size: iconSize).frame(width: iconSize, height: iconSize).clipShape(.rect(cornerRadius: iconSize * 0.24, style: .continuous))
            } else {
                TrackerIcon(path: offer.iconPath, size: iconSize)
            }
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(offer.name).font(font)
                Text(offer.version == nil ? T.common.needsVendetta(version: offer.needsAppVersion ?? "") : offer.description).font(.footnote).muted()
                if let name = offer.repositoryName { Text(T.common.fromPlace(name: name)).font(.caption).muted() }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button(action: add) { Text(T.common.add).foregroundStyle(palette.onPrimary) }
                .buttonStyle(.borderedProminent).tint(palette.primary).buttonBorderShape(.capsule)
                .disabled(offer.version == nil).accessibilityLabel(T.common.addNamed(name: offer.name))
        }
    }
}

private extension AvailableTracker {
    var rowId: String { "\(repository ?? "") \(id)" }
}
