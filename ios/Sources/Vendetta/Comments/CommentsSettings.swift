import SwiftUI
import VendettaCore

/// Which sites they come from, for series and for chapters.
// parity: comments.provider
struct CommentsSettings: View {
    @State private var isBusy = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    var body: some View {
        // `generation` goes up with every change here.
        let _ = app.generation
        let providers = (try? app.core.commentsProviders()) ?? []
        let more = ((try? app.core.availableCommentsProviders()) ?? []).filter { a in !providers.contains { $0.id == a.id } }
        ThemedList {
            shown(providers, .series, T.comments.onSeries, footer: nil, \.onSeries)
            shown(providers, .chapters, T.comments.onChapters, footer: providers.isEmpty ? nil : T.comments.theyShowOnEveryTracker, \.onChapters)
            if !more.isEmpty {
                SwiftUI.Section(T.common.more) {
                    ForEach(more, id: \.id) { provider in
                        HStack(spacing: Sizes.gap) {
                            if let icon = provider.iconUrl {
                                RemoteImage(icon, size: 30).frame(width: 30, height: 30).clipShape(.rect(cornerRadius: 7, style: .continuous))
                            } else {
                                TrackerIcon(path: provider.iconPath, size: 30)
                            }
                            VStack(alignment: .leading, spacing: Sizes.lines) {
                                Text(provider.name)
                                Text(provider.version == nil ? T.common.needsVendetta(version: provider.needsAppVersion ?? "") : provider.description).font(.footnote).foregroundStyle(.secondary)
                                if let name = provider.repositoryName { Text(T.common.fromPlace(name: name)).font(.caption).foregroundStyle(.tertiary) }
                            }
                            Spacer()
                            Button(T.common.add) { change { _ = try await $0.installCommentsProvider(id: provider.id, repository: provider.repository) } }
                                .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).disabled(provider.version == nil).accessibilityLabel(T.common.addNamed(name: provider.name))
                        }
                    }
                }
            }
        }
        .disabled(isBusy)
        .navigationTitle(T.comments.comments)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
    }

    @ViewBuilder private func shown(_ providers: [CommentsProvider], _ place: CommentPlace, _ title: String, footer: String?, _ isOn: KeyPath<CommentsProvider, Bool?>) -> some View {
        let here = providers.filter { $0[keyPath: isOn] != nil }
        if !here.isEmpty {
            SwiftUI.Section {
                ForEach(here, id: \.id) { site in
                    Toggle(isOn: Binding(get: { site[keyPath: isOn] == true }, set: { on in change { try $0.showComments(provider: site.id, place: place, on: on) } })) {
                        HStack(spacing: Sizes.gap) {
                            ProviderIcon(provider: site, size: 30)
                            VStack(alignment: .leading, spacing: Sizes.lines) {
                                Text(site.name)
                                Text(site.description).font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                    }
                    .swipeActions { Button(T.common.remove) { change { try await $0.removeCommentsProvider(id: site.id) } }.tint(.red) }
                }
            } header: { Text(title) } footer: { if let footer { Text(footer) } }
        }
    }
    private func change(_ work: @escaping (Vendetta) async throws -> Void) {
        isBusy = true
        Task {
            do { try await app.changeComments(work) } catch { self.error = error.core }
            isBusy = false
        }
    }
}
