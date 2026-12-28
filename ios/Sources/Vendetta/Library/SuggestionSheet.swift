import SwiftUI
import VendettaCore

/// Suggests one series out of the library.
// parity: library.random
struct SuggestionSheet: View {
    let tracker: String
    /// The ids it can be.
    let shown: [String]
    let open: (SeriesItem) -> Void
    @State private var suggestion: Suggestion?
    @State private var suggestedIds: [String] = []
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ScrollView {
                if let suggestion {
                    SeriesSummary(item: suggestion.item, reason: suggestion.reason, app: app, palette: palette)
                        .id(suggestion.item.id)
                        .padding(Sizes.margin)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .safeAreaInset(edge: .bottom) {
                HStack(spacing: Sizes.gap) {
                    Button { Task { await suggestAnother() } } label: { wideButton(T.library.anotherOne).foregroundStyle(palette.text).pill(prominent: false, palette: palette) }
                        .disabled(shown.count < 2).opacity(shown.count < 2 ? 0.5 : 1)
                    Button {
                        guard let suggestion else { return }
                        dismiss()
                        open(suggestion.item)
                    } label: { wideButton(T.series.open).foregroundStyle(palette.onPrimary).pill(prominent: true, palette: palette) }
                }
                .buttonStyle(.plain)
                .padding(.horizontal, Sizes.margin).padding(.vertical, 8)
            }
            .navigationTitle(T.library.suggestSomething)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .opaqueSheet()
        .task {
            if suggestion == nil { await suggestAnother() }
            // Nothing is left that it could be.
            if suggestion == nil { dismiss() }
        }
    }

    private func wideButton(_ text: String) -> some View { Text(text).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 48) }

    private func suggestAnother() async {
        let found = try? await app.core.runInBackground { [tracker, shown, suggestedIds] core in
            core.logErrors { try $0.suggestSeries(tracker: tracker, shown: shown, seen: suggestedIds, chance: .random(in: 0...1)) }
        }
        guard let found else { return }
        suggestedIds.append(found.item.id)
        suggestion = found
    }
}
