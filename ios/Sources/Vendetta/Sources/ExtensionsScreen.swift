import SwiftUI
import VendettaCore

// parity: sources.extensions
struct ExtensionsScreen: View {
    let place: SourceBackend
    @Environment(AppModel.self) private var app
    @State private var extensions: [VendettaCore.Extension]?
    @State private var busyPackages: Set<String> = []
    @State private var removing: VendettaCore.Extension?
    @State private var query = ""
    @State private var loadError: CoreError?
    @State private var error: CoreError?

    var body: some View {
        ThemedList {
            if let extensions {
                let name = query.trimmingCharacters(in: .whitespaces)
                let found = extensions.filter { name.isEmpty || $0.name.localizedCaseInsensitiveContains(name) }
                let updates = found.filter { $0.isInstalled && $0.hasUpdate }
                let installed = found.filter { $0.isInstalled && !$0.hasUpdate }
                let offered = found.filter { !$0.isInstalled && !$0.isObsolete && SourceLanguages.shows($0.language) }
                // Servers also mark sites that have a little of it, so there it only gets a label.
                let others = offered.filter { place == .server || !$0.isMature || app.matureContent }
                if !updates.isEmpty {
                    SwiftUI.Section {
                        ForEach(updates, id: \.id, content: row)
                    } header: {
                        HStack {
                            Text(T.sources.updates).muted()
                            Spacer()
                            if updates.count > 1 {
                                Button(T.sources.updateAll) { updates.filter { !busyPackages.contains($0.id) }.forEach { change($0, .update) } }.font(.footnote.bold()).textCase(nil)
                            }
                        }
                    }
                }
                section(T.sources.installed, installed)
                section(T.sources.available, others)
                if others.count < offered.count {
                    let hidden = offered.count - others.count
                    Text(T.sources.adultsOnly(hidden))
                        .font(.footnote).muted().listRowBackground(Color.clear)
                }
                if extensions.isEmpty {
                    SwiftUI.Section {
                        NavigationLink(T.sources.addASourceRepository) { ExtensionRepositoriesScreen(place: place, opensAddPrompt: true) }
                    } footer: {
                        Text(T.sources.vendettaComesWithoutAnySources).muted()
                    }
                } else if found.isEmpty || others.count + updates.count + installed.count == 0 && offered.isEmpty {
                    if name.isEmpty {
                        // All are in other languages.
                        NavigationLink { LanguagesScreen(all: Set(extensions.map(\.language)).subtracting(["all"])) } label: { LabeledContent(T.sources.languages, value: T.sources.hiddenCount(extensions.count)) }
                    } else { ContentUnavailableView.search(text: query) }
                }
            } else if let loadError {
                ErrorView(error: loadError, compact: true) { await load(refresh: true) }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .searchable($query, prompt: T.sources.searchSources, isShown: extensions?.isEmpty != true)
        .animation(.default, value: extensions?.filter(\.isInstalled).map(\.id))
        .navigationTitle(T.sources.getSources)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await load(refresh: true) }
        // Coming back from the repositories can bring new ones.
        .onAppear { Task { await load(refresh: false) } }
        .confirmation($removing, { T.common.removeQuestion(name: $0.name) }, message: T.sources.seriesLinkedToItCant, button: T.common.remove) { change($0, .uninstall) }
        .alert(for: $error)
    }

    @ViewBuilder
    private func section(_ title: String, _ items: [VendettaCore.Extension]) -> some View {
        if !items.isEmpty {
            SwiftUI.Section(title) { ForEach(items, id: \.id, content: row) }
        }
    }

    private func row(_ item: VendettaCore.Extension) -> some View {
        LabelValueLayout(spacing: Sizes.gap, below: Sizes.gap) {
            RemoteImage(item.icon, size: 38).frame(width: 38, height: 38).clipShape(.rect(cornerRadius: 9, style: .continuous))
            VStack(alignment: .leading, spacing: 1) {
                Text(item.name)
                LabelValueLayout {
                    Text(SourceLanguages.name(item.language))
                    Text(item.version)
                    if item.isMature { Text("18+").foregroundStyle(.red) }
                    if item.isObsolete { Text(T.sources.noLongerOffered).foregroundStyle(.orange) }
                }
                .font(.caption).muted()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if busyPackages.contains(item.id) {
                ProgressView()
            } else if item.hasUpdate {
                button(T.sources.update, item, .update)
            } else if !item.isInstalled {
                button(T.sources.install, item, .install)
            }
        }
        .swipeActions {
            if item.isInstalled { Button(T.common.remove) { removing = item }.tint(.red) }
        }
        .contextMenu {
            if item.isInstalled { RemoveButton(T.common.remove) { removing = item } }
        }
    }

    private func button(_ title: String, _ item: VendettaCore.Extension, _ kind: ExtensionChange) -> some View {
        Button(title) { change(item, kind) }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
            .accessibilityLabel("\(title) \(item.name)")
    }

    private func load(refresh: Bool) async {
        loadError = nil
        do {
            let known = try await app.core.extensions(place: place, refresh: refresh)
            extensions = known.isEmpty && !refresh && place == .server ? try await app.core.extensions(place: place, refresh: true) : known
            app.handleExtensionUpdates(extensions ?? [], at: place)
        } catch {
            if error.isCancellation { return }
            // One repository that doesn't answer leaves the others.
            if refresh, let known = try? await app.core.extensions(place: place, refresh: false) { extensions = known }
            if extensions == nil { loadError = error.core } else { self.error = error.core }
        }
    }
    private func change(_ item: VendettaCore.Extension, _ kind: ExtensionChange) {
        busyPackages.insert(item.id)
        Task {
            do { try await app.core.changeExtension(place: place, id: item.id, change: kind) } catch { self.error = error.core }
            app.downloads.run("a source was installed or removed")
            await load(refresh: false)
            busyPackages.remove(item.id)
        }
    }
}
