import SwiftUI
import VendettaCore

// parity: sources.server, sources.komga
struct ConnectServer: View {
    let place: SourcePlace
    @Environment(AppModel.self) private var app
    @State private var address = ""
    @State private var user = ""
    @State private var password = ""
    @State private var isBusy = false
    @State private var error: CoreError?

    private var isKomga: Bool { place == .komga }

    var body: some View {
        SwiftUI.Section {
            TextField(T.sources.address, text: $address, prompt: Text(verbatim: isKomga ? "192.168.1.10:25600" : "192.168.1.10:4567"))
                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
            TextField(isKomga ? T.servers.email : T.sources.userName, text: $user, prompt: Text(isKomga ? T.servers.email : T.sources.userNameIfItHas))
                .textContentType(.username).keyboardType(isKomga ? .emailAddress : .default).textInputAutocapitalization(.never).autocorrectionDisabled()
            if isKomga || !user.isEmpty { SecureField(T.sources.password, text: $password).textContentType(.password) }
            Button {
                error = nil
                isBusy = true
                Task {
                    do { try await app.connect(place, address: address, user: user, password: password) } catch { self.error = error.core }
                    isBusy = false
                }
            } label: {
                HStack {
                    Text(isBusy ? T.sources.connecting : T.sources.connect)
                    if isBusy { Spacer(); ProgressView() }
                }
            }
            .disabled(address.isEmpty || isBusy || isKomga && user.isEmpty)
        } header: {
            Text(T.sources.server)
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error { Text("\(error.title)\n\(error.detail)").foregroundStyle(.red) }
                Text(isKomga ? T.servers.komgaText : T.sources.suwayomiIsAFreeProgram)
                if isKomga {
                    Link(T.servers.getKomga, destination: URL(string: "https://komga.org")!)
                } else {
                    Link(T.sources.getSuwayomi, destination: URL(string: "https://github.com/Suwayomi/Suwayomi-Server")!)
                }
            }
        }
    }
}
