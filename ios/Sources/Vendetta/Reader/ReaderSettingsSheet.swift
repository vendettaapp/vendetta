import SwiftUI
import VendettaCore

extension EnvironmentValues {
    /// Closes the settings and opens the page to crop it. Only the reader has one.
    // parity: reader.crop-by-hand
    @Entry var cropByHand: (() -> Void)? = nil
}

/// The settings sheet of the reader. Changes are visible behind it at once.
// parity: reader.kind-settings
struct ReaderSettingsSheet: View {
    let model: ReaderModel
    @AppStorage("reader.settings.for") private var selectedTab = Tab.series
    private enum Tab: String { case all, kind, series }
    /// The type of the series can be unknown.
    private var tab: Tab { selectedTab == .kind && model.seriesKind == nil ? .series : selectedTab }
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Picker(T.reader.settingsFor, selection: Binding(get: { tab }, set: { selectedTab = $0 })) {
                    Text(T.reader.allSeries).tag(Tab.all)
                    if let kind = model.seriesKind { Text(Texts.observed(kind.label())).tag(Tab.kind) }
                    Text(T.reader.thisSeries).tag(Tab.series)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, Sizes.margin)
                .padding(.vertical, 8)
                SettingsForm(kind: form).contentMargins(.top, 8, for: .scrollContent)
            }
            .themedBackground(palette)
            .navigationTitle(T.reader.reader)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } }
            }
        }
        .environment(\.slidersFadeSheet, true)
        .environment(\.cropByHand, cropByHand)
        .modifier(UndoBar(bottom: 8))
        .opaqueSheet()
        .onAppear {
            // Selects the tab whose settings apply to this series.
            switch model.app.core.logErrors({ try $0.customReaderScope(series: model.scope) }) ?? nil {
            case .series: selectedTab = .series
            case .kind: selectedTab = .kind
            case .all, nil: break
            }
        }
        // Also at full height, or the page behind it would be darkened while a slider is moved.
        .presentationBackgroundInteraction(.enabled)
    }
    private func cropByHand() {
        dismiss()
        Task { do { try await model.startSeriesCrop() } catch { if !error.isCancellation { error.core.tell() } } }
    }
    private var form: SettingsKind {
        switch tab {
        case .all: .reader(.all, usual: model.mode, part: .quick, reading: model.scope)
        case .kind: .reader(model.seriesKind.map { .kind(kind: $0) } ?? .all, usual: model.mode, part: .quick, reading: model.scope)
        case .series: .reader(model.scope, usual: model.defaultMode, part: .quick, reading: model.scope)
        }
    }
}
