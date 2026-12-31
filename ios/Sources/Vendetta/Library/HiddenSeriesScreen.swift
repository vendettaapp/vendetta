import SwiftUI
import VendettaCore

/// Which series don't show in lists and search.
// parity: page.hide-kinds, page.hide-words
struct HiddenSeriesScreen: View {
    let tracker: Tracker
    @State private var hidden: [SeriesItem] = []
    /// As they are being typed.
    @State private var words = AppSettings.shared.hiddenWords.joined(separator: ", ")
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(SeriesKind.allCases, id: \.self) { kind in
                    Toggle(Texts.observed(kind.label()), isOn: Binding { !settings.hiddenKinds.contains(kind) } set: { _ in
                        settings.hiddenKinds.toggle(kind)
                        app.hidingChanged()
                    })
                }
            } header: { Text(T.hiding.types).muted() } footer: { Text(T.hiding.typesText).muted() }
            SwiftUI.Section {
                LabeledContent(T.comments.words) { TextField(T.comments.wordsHint, text: $words).multilineTextAlignment(.trailing).autocorrectionDisabled().onSubmit(hideWords).submitLabel(.done) }
                NavigationLink { GenreColorsScreen(tracker: tracker) } label: {
                    let genres = settings.hiddenGenres[tracker.id]?.count ?? 0
                    if genres > 0 { LabeledContent(T.genres.genres) { Text(Texts.number(genres)) } } else { Text(T.genres.genres) }
                }
            } footer: { Text(T.hiding.wordsText).muted() }
            SwiftUI.Section {
                ForEach(hidden, id: \.id) { item in
                    HStack(spacing: Sizes.gap) {
                        Button { app.show(item.id, of: tracker.id) } label: {
                            HStack(spacing: Sizes.gap) {
                                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                                Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                                Spacer(minLength: 0)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        Button(T.categories.showAgain) {
                            app.unhide(item)
                        }
                        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                    }
                }
            } header: { if !hidden.isEmpty { Text(T.hiding.byYou).muted() } } footer: { Text(T.settings.hiddenWithHideThisSeriesIn).muted() }
        }
        .navigationTitle(T.categories.hiddenSeries)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear(perform: loadHidden)
        // Also after "Undo".
        .onChange(of: settings.revision) { withAnimation { loadHidden() } }
        .onDisappear(perform: hideWords)
    }

    private func loadHidden() { hidden = app.core.logErrors { try $0.ignoredSeries(tracker: tracker.id) } ?? [] }
    private func hideWords() {
        let new = splitWords(text: words)
        guard new != settings.hiddenWords else { return }
        settings.hiddenWords = new
        app.hidingChanged()
    }
}
