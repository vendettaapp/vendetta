import SwiftUI
import VendettaCore

/// Adds a server of the user's own, or changes one.
// parity: sources.servers
struct ServerScreen: View {
    /// Nothing for a new one.
    var server: SourceServer?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ThemedList { ConnectServer(server: server) { dismiss() } }
            .navigationTitle(server == nil ? T.servers.addServer : T.servers.editServer)
            .navigationBarTitleDisplayMode(.inline)
    }
}

extension ServerKind {
    var symbol: String {
        switch self {
        case .komga, .kavita: "books.vertical.fill"
        case .suwayomi: "server.rack"
        }
    }
    var color: Color {
        switch self {
        case .komga: .indigo
        case .kavita: .green
        case .suwayomi: .gray
        }
    }
}

/// Where it is and how to get in.
// parity: sources.server, sources.komga, sources.kavita
struct ConnectServer: View {
    let server: SourceServer?
    var done: () -> Void = {}
    @Environment(AppModel.self) private var app
    @State private var kind: ServerKind
    @State private var address: String
    @State private var remoteAddress: String
    @State private var userName: String
    @State private var password = ""
    @State private var isBusy = false
    @State private var error: CoreError?

    init(server: SourceServer?, done: @escaping () -> Void = {}) {
        (self.server, self.done) = (server, done)
        _kind = State(initialValue: server?.kind ?? .komga)
        _address = State(initialValue: server.map { displayUrl(url: $0.url) } ?? "")
        _remoteAddress = State(initialValue: server?.remoteUrl.map(displayUrl) ?? "")
        _userName = State(initialValue: server?.userName ?? "")
    }

    /// Its login belongs to the addresses that it was given for.
    private var isKnown: Bool { server.map { canReuseLogin(server: $0, address: address, away: remoteAddress) } ?? false }
    private var needsPassword: Bool { server?.isDisconnected == false && !isKnown && !address.isEmpty && (kind.form().userLabel == nil || !userName.isEmpty) }
    private var kinds: [ServerKind] { app.core.logErrors { try $0.availableServerKinds() } ?? [] }

    var body: some View {
        let form = kind.form()
        if server == nil {
            SwiftUI.Section {
                Picker(T.sources.server, selection: $kind) { ForEach(kinds, id: \.self) { Text($0.label()) } }.pickerStyle(.segmented).labelsHidden()
            }
            .listRowBackground(Color.clear).listRowInsets(EdgeInsets())
        }
        SwiftUI.Section {
            TextField(T.sources.address, text: $address, prompt: Text(verbatim: form.urlExample)).addressField()
            if let name = form.userLabel {
                TextField(name, text: $userName, prompt: Text(name))
                    .textContentType(.username).keyboardType(form.isUserEmail ? .emailAddress : .default).textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            if form.userLabel == nil || form.requiresLogin || !userName.isEmpty {
                SecureField(form.passwordLabel, text: $password, prompt: Text(isKnown ? T.servers.unchanged : form.passwordLabel)).textContentType(.password)
            }
            TextField(T.servers.away, text: $remoteAddress, prompt: Text(T.servers.away)).addressField()
            Button {
                error = nil
                isBusy = true
                Task {
                    let entry = ServerInput(kind: kind, url: address, remoteUrl: remoteAddress, userName: userName, password: password)
                    do {
                        try await app.connect(entry, id: server?.id)
                        done()
                    } catch { self.error = error.core }
                    isBusy = false
                }
            } label: {
                HStack {
                    Text(isBusy ? T.sources.connecting : T.sources.connect)
                    if isBusy { Spacer(); ProgressView() }
                }
            }
            .disabled(address.isEmpty || isBusy || form.requiresLogin && (form.userLabel != nil && userName.isEmpty || password.isEmpty && !isKnown))
        } header: {
            Text(T.sources.server).muted()
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error {
                    Text(error.sentences).foregroundStyle(.red)
                    // Everything else is on this screen.
                    if let step = describeError(error: error).suggestedAction, step.target == .systemSettings { Button(step.label) { Browser.openSystemSettings() }.font(.footnote) }
                }
                if needsPassword { Text(T.servers.loginAgain).muted() }
                // Android allows that, and warns.
                if isInsecureUrl(address: address) || isInsecureUrl(address: remoteAddress) { Text(T.device.withoutHttpsOnlyServersOn).muted() }
                if !remoteAddress.isEmpty { Text(T.servers.awayText).muted() }
                Text(form.description).muted()
                if let site = URL(string: form.websiteUrl) { Link(form.websiteLabel, destination: site) }
            }
        }
        .onChange(of: kind) { error = nil }
    }
}

private extension View {
    func addressField() -> some View { keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled() }
}
