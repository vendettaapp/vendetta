import SwiftUI
import VendettaCore

/// Opened while reading, so every change shows right away behind it.
struct ReaderSettingsSheet: View {
    let model: ReaderModel
    @AppStorage("reader.settings.series") private var isForSeries = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            SettingsForm(kind: isForSeries ? .reader(series: model.item.id, usual: model.usual) : .reader(series: nil, usual: model.mode))
                .contentMargins(.top, 8, for: .scrollContent)
                .navigationTitle(T.reader.reader)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .principal) {
                        Picker(T.reader.settingsFor, selection: $isForSeries) {
                            Text(T.reader.allSeries).tag(false)
                            Text(T.reader.thisSeries).tag(true)
                        }
                        .pickerStyle(.segmented)
                        .fixedSize()
                    }
                    ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } }
                }
        }
        .solidSheet()
        .presentationBackgroundInteraction(.enabled(upThrough: .medium))
    }
}
