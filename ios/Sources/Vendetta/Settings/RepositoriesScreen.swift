import SwiftUI
import VendettaCore

struct RepositoriesLink: View {
    var body: some View {
        SwiftUI.Section {
            NavigationLink { RepositoriesScreen() } label: { Label(T.trackers.repositories, systemImage: "shippingbox.fill").labelStyle(TileLabel(color: .brown)) }
        }
    }
}

/// Where trackers can come from, besides the app itself.
// parity: trackers.repositories
struct RepositoriesScreen: View {
    @Environment(AppModel.self) private var app
    @State private var repositories: [Repository] = []
    @State private var address = ""
    @State private var isAsking = false
    @State private var isBusy = false
    @State private var error: CoreError?
    @State private var trusting: Repository?
    @State private var removing: Repository?

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(repositories, id: \.url) { repository in
                    row(repository)
                        // Without the role: with it, the row leaves at once and comes back while the question is open.
                        .swipeActions {
                            Button(T.common.remove) { removing = repository }.tint(.red)
                        }
                }
                Button(T.trackers.addRepository, systemImage: "plus") { isAsking = true }.disabled(isBusy)
            } footer: {
                Text(T.trackers.trackersFromARepositoryCan)
            }
        }
        .animation(.default, value: repositories.map(\.url))
        .navigationTitle(T.trackers.repositories)
        .navigationBarTitleDisplayMode(.inline)
        .overlay { if isBusy { ProgressView() } }
        .refreshable { await work { try await app.updateTrackers(force: true) } }
        .onAppear(perform: reload)
        .alert(T.trackers.addRepository2, isPresented: $isAsking) {
            TextField("https://", text: $address).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled() // not translated
            Button(T.common.add) {
                let entered = address
                address = ""
                Task { await work { _ = try await app.core.addRepository(address: entered) } }
            }
            Button(T.common.cancel, role: .cancel) {}
        } message: {
            Text(T.trackers.enterTheRepositorysWebAddress)
        }
        .confirmationDialog(T.trackers.trustTheNewKey, isPresented: Binding(get: { trusting != nil }, set: { if !$0 { trusting = nil } }),
                            titleVisibility: .visible, presenting: trusting) { repository in
            Button(T.trackers.trustNewKey) {
                Task {
                    await work {
                        try await app.core.trustRepositoryKey(url: repository.url)
                        try await app.updateTrackers(force: true)
                    }
                }
            }
        } message: { repository in
            Text(T.trackers.newSigner(repository: repository.name))
        }
        .asking($removing, { T.common.removeQuestion(name: $0.name) }, button: T.common.remove) { repository in attempt { try app.core.removeRepository(url: repository.url) } }
        .alert(for: $error)
    }

    private func row(_ repository: Repository) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(repository.name).font(.headline)
            Text(repository.url).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            HStack(spacing: 10) {
                Text(T.counts.trackers(repository.trackers))
                if repository.keyChanged {
                    Button(T.trackers.signingKeyChanged, systemImage: "exclamationmark.triangle.fill") { trusting = repository }
                        .buttonStyle(.borderless).foregroundStyle(.orange)
                } else {
                    Label(repository.signed ? T.trackers.signed : T.trackers.notSigned, systemImage: repository.signed ? "checkmark.seal" : "seal")
                }
            }
            .font(.caption).foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
    }

    private func reload() { attempt { repositories = try app.core.repositories() } }

    private func attempt(_ action: () throws -> Void) {
        do {
            try action()
            repositories = try app.core.repositories()
        } catch { self.error = error.core }
    }
    private func work(_ action: () async throws -> Void) async {
        isBusy = true
        do { try await action() } catch { if !error.isCancellation { self.error = error.core } }
        isBusy = false
        reload()
    }
}
