import SwiftUI
import VendettaCore

// parity: sources.repositories
struct ExtensionRepositoriesScreen: View {
    let place: SourceBackend
    /// Asks for one at once, and goes back when it is there.
    var opensAddPrompt = false
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var repositories: [ExtensionRepository]?
    @State private var address = ""
    @State private var isAsking = false
    @State private var isBusy = false
    @State private var error: CoreError?
    @State private var removing: ExtensionRepository?

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(repositories ?? [], id: \.url) { repository in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(repository.name).font(.headline)
                        Text(repository.url).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    }
                    // Without the role: with it, the row leaves at once and comes back while the question is open.
                    .swipeActions {
                        Button(T.common.remove) { removing = repository }.tint(.red)
                    }
                }
                Button(T.sources.addRepository, systemImage: "plus") { isAsking = true }.disabled(isBusy)
            } footer: {
                Text(place == .device ? T.sources.runInside : T.sources.runOnServer)
            }
        }
        .animation(.default, value: repositories?.map(\.url))
        .navigationTitle(T.sources.sourceRepositories)
        .navigationBarTitleDisplayMode(.inline)
        .overlay { if isBusy || repositories == nil && error == nil { ProgressView() } }
        .task {
            await load()
            if opensAddPrompt { isAsking = true }
        }
        .alert(T.sources.addRepository2, isPresented: $isAsking) {
            TextField("https://", text: $address).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled() // not translated
            Button(T.common.add) {
                let entered = address
                address = ""
                work {
                    try await app.core.addExtensionRepository(place: place, url: entered)
                    // Here, adding it already fetched its list.
                    if place == .server { _ = try await app.core.extensions(place: place, refresh: true) }
                    if opensAddPrompt { dismiss() }
                }
            }
            Button(T.common.cancel, role: .cancel) {}
        } message: {
            Text(T.sources.enterTheAddressOfThe)
        }
        .confirmation($removing, { T.common.removeQuestion(name: $0.name) }, button: T.common.remove) { repository in
            work { try await app.core.removeExtensionRepository(place: place, url: repository.url) }
        }
        .alert(for: $error)
    }

    private func load() async {
        do { repositories = try await app.core.extensionRepositories(place: place) } catch {
            if !error.isCancellation { self.error = error.core }
        }
    }
    private func work(_ action: @escaping () async throws -> Void) {
        isBusy = true
        Task {
            do { try await action() } catch { self.error = error.core }
            await load()
            isBusy = false
        }
    }
}
