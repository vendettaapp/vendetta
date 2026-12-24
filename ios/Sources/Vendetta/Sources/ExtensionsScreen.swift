import SwiftUI
import VendettaCore

// parity: sources.extensions
struct ExtensionsScreen: View {
    let place: SourcePlace
    @Environment(AppModel.self) private var app
    @State private var extensions: [VendettaCore.Extension]?
    @State private var busy: Set<String> = []
    @State private var removing: VendettaCore.Extension?
    @State private var query = ""
    @State private var failure: CoreError?
    @State private var error: CoreError?

    var body: some View {
        ThemedList {
            if let extensions {
                let found = extensions.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
                let updates = found.filter { $0.installed && $0.hasUpdate }
                let installed = found.filter { $0.installed && !$0.hasUpdate }
                let offered = found.filter { !$0.installed && !$0.obsolete && SourceLanguages.shows($0.language) }
                // Servers also mark sites that have a little of it, so there it only gets a label.
                let others = offered.filter { place == .server || !$0.mature || app.matureContent }
                if !updates.isEmpty {
                    SwiftUI.Section {
                        ForEach(updates, id: \.id, content: row)
                    } header: {
                        HStack {
                            Text(T.sources.updates)
                            Spacer()
                            if updates.count > 1 {
                                Button(T.sources.updateAll) { updates.filter { !busy.contains($0.id) }.forEach { change($0, .update) } }.font(.footnote.bold()).textCase(nil)
                            }
                        }
                    }
                }
                section(T.sources.installed, installed)
                section(T.sources.available, others)
                if others.count < offered.count {
                    let hidden = offered.count - others.count
                    Text(T.sources.adultsOnly(hidden))
                        .font(.footnote).foregroundStyle(.secondary).listRowBackground(Color.clear)
                }
                if extensions.isEmpty {
                    SwiftUI.Section {
                        NavigationLink(T.sources.addASourceRepository) { ExtensionRepositoriesScreen(place: place) }
                    } footer: {
                        Text(T.sources.vendettaComesWithoutAnySources)
                    }
                } else if found.isEmpty || others.count + updates.count + installed.count == 0 && offered.isEmpty {
                    ContentUnavailableView.search(text: query)
                }
            } else if let failure {
                ErrorView(error: failure, compact: true) { await load(refresh: true) }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: T.sources.searchSources)
        .animation(.default, value: extensions?.filter(\.installed).map(\.id))
        .navigationTitle(T.sources.getSources)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await load(refresh: true) }
        // Coming back from the repositories can bring new ones.
        .onAppear { Task { await load(refresh: false) } }
        .confirmationDialog(T.common.removeQuestion(name: removing?.name ?? ""), isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible, presenting: removing) { item in
            Button(T.common.remove, role: .destructive) { change(item, .uninstall) }
        } message: { _ in
            Text(T.sources.seriesLinkedToItCant)
        }
        .alert(for: $error)
    }

    @ViewBuilder
    private func section(_ title: String, _ items: [VendettaCore.Extension]) -> some View {
        if !items.isEmpty {
            SwiftUI.Section(title) { ForEach(items, id: \.id, content: row) }
        }
    }

    private func row(_ item: VendettaCore.Extension) -> some View {
        HStack(spacing: 12) {
            RemoteImage(item.icon, size: 38).frame(width: 38, height: 38).clipShape(.rect(cornerRadius: 9, style: .continuous))
            VStack(alignment: .leading, spacing: 1) {
                Text(item.name)
                HStack(spacing: 6) {
                    Text(SourceLanguages.name(item.language))
                    Text(item.version)
                    if item.mature { Text("18+").foregroundStyle(.red) }
                    if item.obsolete { Text(T.sources.noLongerOffered).foregroundStyle(.orange) }
                }
                .font(.caption).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            if busy.contains(item.id) {
                ProgressView()
            } else if item.hasUpdate {
                button(T.sources.update, item, .update)
            } else if !item.installed {
                button(T.sources.install, item, .install)
            }
        }
        .swipeActions {
            if item.installed { Button(T.common.remove) { removing = item }.tint(.red) }
        }
        .contextMenu {
            if item.installed { Button(T.common.remove, systemImage: "trash", role: .destructive) { removing = item } }
        }
    }

    private func button(_ title: String, _ item: VendettaCore.Extension, _ kind: ExtensionChange) -> some View {
        Button(title) { change(item, kind) }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
            .accessibilityLabel("\(title) \(item.name)")
    }

    private func load(refresh: Bool) async {
        failure = nil
        do {
            let known = try await app.core.extensions(place: place, refresh: refresh)
            extensions = known.isEmpty && !refresh && place == .server ? try await app.core.extensions(place: place, refresh: true) : known
            app.found(extensions ?? [], at: place)
        } catch {
            if error.isCancellation { return }
            // One repository that doesn't answer leaves the others.
            if refresh, let known = try? await app.core.extensions(place: place, refresh: false) { extensions = known }
            if extensions == nil { failure = error.core } else { self.error = error.core }
        }
    }
    private func change(_ item: VendettaCore.Extension, _ kind: ExtensionChange) {
        busy.insert(item.id)
        Task {
            do { try await app.core.changeExtension(place: place, id: item.id, change: kind) } catch { self.error = error.core }
            await load(refresh: false)
            busy.remove(item.id)
        }
    }
}
