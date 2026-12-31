import SwiftUI
import VendettaCore

/// Series that the tracker doesn't have in the library anymore, to bring them back or let them go.
// parity: library.gone
struct RemovedSeriesSheet: View {
    let tracker: Tracker
    let library: LibraryModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    ForEach(library.removedSeries) { entry in
                        HStack(spacing: Sizes.gap) {
                            Cover(url: entry.item.cover, width: Sizes.cover, isMature: entry.item.mature)
                            VStack(alignment: .leading, spacing: 8) {
                                Text(entry.item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                                HStack(spacing: 8) {
                                    Button(T.library.addAgain) { resolve([entry.item.id], true) }
                                    Button(T.library.leaveOut) { resolve([entry.item.id], false) }
                                }
                                .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                            }
                        }
                    }
                } footer: { Text(T.library.goneText(tracker: tracker.site)).muted() }
                if library.removedSeries.count > 1 {
                    SwiftUI.Section {
                        Button(T.library.addAllAgain) { resolve(library.removedSeries.map(\.item.id), true) }
                        Button(T.library.leaveAllOut) { resolve(library.removedSeries.map(\.item.id), false) }
                    }
                }
            }
            .animation(.snappy, value: library.removedSeries.count)
            .navigationTitle(T.library.goneTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .modifier(UndoBar(bottom: 8))
        .opaqueSheet()
    }

    private func resolve(_ series: [String], _ restores: Bool) {
        Task {
            await library.resolveRemovedSeries(series, restores: restores)
            if library.removedSeries.isEmpty { dismiss() }
        }
    }
}
