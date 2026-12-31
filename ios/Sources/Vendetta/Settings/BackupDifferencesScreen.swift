import SwiftUI
import VendettaCore

/// What isn't as it was in a backup, to take single series back.
// parity: backup.changes
struct BackupDifferencesScreen: View {
    let backup: Data
    let done: (String) -> Void
    @State private var series: [ChangedSeries]?
    @State private var picked: Set<String> = []
    @State private var error: CoreError?
    @State private var isBusy = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    private func id(_ series: ChangedSeries) -> String { "\(series.tracker) \(series.item.id)" }

    var body: some View {
        NavigationStack {
            Group {
                if let series, series.isEmpty {
                    ContentUnavailableView(T.backup.nothingChanged, systemImage: "checkmark.circle")
                } else if let series {
                    ThemedList {
                        SwiftUI.Section { ForEach(series, id: \.self, content: row) } footer: { Text(T.backup.whatChangedText).muted() }
                    }
                } else if let error {
                    ErrorView(error: error) { await load() }
                } else {
                    ProgressView()
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .themedBackground(palette)
            .navigationTitle(T.backup.whatChanged)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button(T.backup.restore, action: restoreSelected).disabled(picked.isEmpty || isBusy) }
            }
        }
        .task { await load() }
        .alert(for: Binding(get: { series == nil ? nil : error }, set: { error = $0 }))
    }

    private func row(_ series: ChangedSeries) -> some View {
        let isOn = picked.contains(id(series))
        return Button { picked.formSymmetricDifference([id(series)]) } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: series.item.cover, width: Sizes.cover, isMature: series.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(series.item.title).font(.subheadline.weight(.semibold)).foregroundStyle(Color.primary).lineLimit(2)
                    Text([series.backupText, series.currentText, app.trackers.count > 2 ? series.trackerName : nil].compactMap(\.self).joined(separator: "\n")).font(.footnote).foregroundStyle(palette.muted)
                }
                Spacer(minLength: 0)
                Image(systemName: isOn ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isOn ? palette.mark : palette.muted.opacity(0.5))
            }
            .contentShape(.rect)
        }
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func load() async {
        error = nil
        do { series = try await app.core.runInBackground { try $0.seriesChangedSince(backup: backup) } } catch { self.error = error.core }
    }
    private func restoreSelected() {
        let chosen = (series ?? []).filter { picked.contains(id($0)) }
        isBusy = true
        Task {
            do {
                try await app.core.runInBackground { try $0.restoreSeries(series: chosen) }
                app.librariesChanged()
                done(T.backup.tookBack(chosen.count))
                dismiss()
            } catch { self.error = error.core }
            isBusy = false
        }
    }
}
