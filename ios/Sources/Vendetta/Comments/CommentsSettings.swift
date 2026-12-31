import SwiftUI
import VendettaCore

/// Which sites comments come from, for series and for chapters.
// parity: comments.provider
struct CommentsSettings: View {
    @State private var isBusy = false
    @State private var error: CoreError?
    /// The hidden words as they are being typed.
    @State private var hiddenWords = ""
    @Environment(AppModel.self) private var app

    var body: some View {
        // `contentRevision` goes up with every change here.
        let _ = app.contentRevision
        let providers = app.core.logErrors { try $0.commentsProviders() } ?? []
        let hidden = app.core.logErrors { try $0.commentFilters() }
        let more = (app.core.logErrors { try $0.fetchAvailableCommentsProviders() } ?? []).filter { a in !providers.contains { $0.id == a.id } }
        ThemedList {
            providerToggles(providers, .series, T.comments.onSeries, footer: nil, \.showsOnSeries)
            providerToggles(providers, .chapters, T.comments.onChapters, footer: providers.isEmpty ? nil : T.comments.theyShowOnEveryTracker, \.showsOnChapters)
            // parity: comments.hide
            if !providers.isEmpty {
                SwiftUI.Section {
                    LabeledContent(T.comments.words) { TextField(T.comments.wordsHint, text: $hiddenWords).multilineTextAlignment(.trailing).autocorrectionDisabled().onSubmit(hideWords).submitLabel(.done) }
                    ForEach(hidden?.hiddenAuthors ?? [], id: \.self) { person in
                        Label(person, systemImage: "person.slash")
                            .swipeActions { Button(T.common.remove) { update { try $0.setCommentAuthorHidden(person: person, hidden: false) } }.tint(.red) }
                    }
                } header: { Text(T.comments.hidden).muted() } footer: { Text(T.comments.hiddenText).muted() }
            }
            if !more.isEmpty {
                SwiftUI.Section(T.common.more) {
                    ForEach(more, id: \.id) { provider in
                        AvailableTrackerRow(offer: provider, iconSize: 30) { update { _ = try await $0.installCommentsProvider(id: provider.id, repository: provider.repository) } }
                    }
                }
            }
        }
        .disabled(isBusy)
        .navigationTitle(T.comments.comments)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
        .onAppear { hiddenWords = app.core.logErrors { try $0.commentFilters() }?.hiddenWords ?? "" }
        .onDisappear(perform: hideWords)
    }

    @ViewBuilder private func providerToggles(_ providers: [CommentsProvider], _ place: CommentTarget, _ title: String, footer: String?, _ isOn: KeyPath<CommentsProvider, Bool?>) -> some View {
        let here = providers.filter { $0[keyPath: isOn] != nil }
        if !here.isEmpty {
            SwiftUI.Section {
                ForEach(here, id: \.id) { site in
                    Toggle(isOn: Binding(get: { site[keyPath: isOn] == true }, set: { on in update { try $0.setCommentsEnabled(provider: site.id, target: place, isEnabled: on) } })) {
                        HStack(spacing: Sizes.gap) {
                            ProviderIcon(provider: site, size: 30)
                            VStack(alignment: .leading, spacing: Sizes.lines) {
                                Text(site.name)
                                Text(site.description).font(.footnote).muted()
                            }
                        }
                    }
                    .swipeActions { Button(T.common.remove) { update { try await $0.removeCommentsProvider(id: site.id) } }.tint(.red) }
                }
            } header: { Text(title).muted() } footer: { if let footer { Text(footer).muted() } }
        }
    }
    private func hideWords() {
        guard hiddenWords != app.core.logErrors({ try $0.commentFilters() })?.hiddenWords else { return }
        update { [hiddenWords] in try $0.setHiddenCommentWords(words: hiddenWords) }
    }
    private func update(_ work: @escaping (Vendetta) async throws -> Void) {
        isBusy = true
        Task {
            do { try await app.updateCommentSettings(work) } catch { self.error = error.core }
            isBusy = false
        }
    }
}
